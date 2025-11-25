use rd_core::capture::{CaptureEngine, MonitorInfo};
use rd_core::net::P2PNetwork;
use rd_core::streaming::{StreamManager, Packet};
use rd_core::codec::{MjpegEncoder, Encoder};
use tauri::{Emitter, State};
use std::sync::Arc;
use tokio::sync::Mutex as AsyncMutex;

use rd_core::signaling::SignalMessage;
use tokio::sync::mpsc::Sender;

struct AppState {
    network: Arc<AsyncMutex<Option<P2PNetwork>>>,
    stream_manager: Arc<AsyncMutex<Option<StreamManager>>>,
    signaling_tx: Arc<AsyncMutex<Option<Sender<SignalMessage>>>>,
    password: Arc<AsyncMutex<String>>,
}

#[tauri::command]
async fn start_server(port: u16, state: State<'_, AppState>) -> Result<String, String> {
    let addr = format!("0.0.0.0:{}", port).parse().map_err(|e: std::net::AddrParseError| e.to_string())?;
    let network = P2PNetwork::new_server(addr).map_err(|e| e.to_string())?;
    let endpoint = network.endpoint.clone(); // Assuming endpoint is public or accessible
    *state.network.lock().await = Some(network);

    // Generate random password
    let password = format!("{:06}", rand::random::<u32>() % 1000000);
    *state.password.lock().await = password.clone();
    let password_clone = password.clone();

    let stream_manager_state = state.stream_manager.clone();
    let password_state = state.password.clone();
    
    // Spawn a task to accept connections
    tokio::spawn(async move {
        println!("Waiting for incoming connection...");
        if let Some(connecting) = endpoint.accept().await {
            match connecting.await {
                Ok(connection) => {
                    println!("New connection from {}", connection.remote_address());
                    
                    // Auth Handshake
                    let mut stream_manager = StreamManager::new(connection.clone());
                    
                    match stream_manager.accept_packet().await {
                        Ok(Packet::Auth { password: client_password }) => {
                            let my_password = password_state.lock().await;
                            if *my_password == client_password {
                                // Send Success
                                let _ = stream_manager.send_packet(Packet::AuthResponse { success: true }).await;
                            } else {
                                // Send Failure and Close
                                let _ = stream_manager.send_packet(Packet::AuthResponse { success: false }).await;
                                connection.close(0u32.into(), b"Invalid Password");
                                return;
                            }
                        }
                        _ => {
                            connection.close(0u32.into(), b"Auth Required");
                            return;
                        }
                    }

                    *stream_manager_state.lock().await = Some(stream_manager);
                    
                    // Start streaming loop (simple PoC: stream monitor 0)
                    let sm = stream_manager_state.clone();
                    tokio::spawn(async move {
                        let mut encoder = MjpegEncoder::new(80); // Quality 80
                        loop {
                            let capture_result = CaptureEngine::capture_screen(0); // Capture monitor 0
                            match capture_result {
                                Ok(img) => {
                                    if let Ok(encoded) = encoder.encode(img) {
                                        let packet = Packet::VideoFrame(encoded);
                                        
                                        let mut sm_lock = sm.lock().await;
                                        if let Some(manager) = sm_lock.as_mut() {
                                            if let Err(e) = manager.send_packet(packet).await {
                                                println!("Failed to send packet: {}", e);
                                                break;
                                            }
                                        } else {
                                            break;
                                        }
                                    }
                                }
                                Err(e) => println!("Capture failed: {}", e),
                            }
                            tokio::time::sleep(tokio::time::Duration::from_millis(33)).await; // ~30 FPS
                        }
                    });
                    
                    // Spawn input receiving task
                    let connection_clone_for_input = connection.clone();
                    tokio::spawn(async move {
                        let stream_manager = StreamManager::new(connection_clone_for_input);
                        let mut input_engine = rd_core::input::InputEngine::new().unwrap();
                        loop {
                            match stream_manager.accept_packet().await {
                                Ok(Packet::InputEvent(event)) => {
                                    input_engine.execute_event(event);
                                }
                                Err(e) => {
                                    println!("Input stream error: {}", e);
                                    break;
                                }
                                _ => {}
                            }
                        }
                    });
                    
                    // Spawn Clipboard Poller (Host -> Client)
                    let sm_for_clipboard = stream_manager_state.clone();
                    tokio::spawn(async move {
                        if let Ok(mut clipboard) = arboard::Clipboard::new() {
                            let mut last_text = clipboard.get_text().unwrap_or_default();
                            loop {
                                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                                if let Ok(text) = clipboard.get_text() {
                                    if text != last_text {
                                        last_text = text.clone();
                                        println!("Clipboard changed: {}", text);
                                        let packet = Packet::ClipboardText(text);
                                        
                                        let mut sm_lock = sm_for_clipboard.lock().await;
                                        if let Some(manager) = sm_lock.as_mut() {
                                            if let Err(e) = manager.send_packet(packet).await {
                                                println!("Failed to send clipboard: {}", e);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    });
                }
                Err(e) => println!("Connection failed: {}", e),
            }
        }
    });

    Ok(format!("Server started on port {}. Password: {}", port, password_clone))
}

#[tauri::command]
async fn connect_to_peer(ip: String, password: String, state: State<'_, AppState>, app_handle: tauri::AppHandle) -> Result<String, String> {
    let addr = ip.parse().map_err(|e: std::net::AddrParseError| e.to_string())?;
    
    let mut network_lock = state.network.lock().await;
    if network_lock.is_none() {
        let bind_addr = "0.0.0.0:0".parse().unwrap();
        let new_network = P2PNetwork::new_client(bind_addr).map_err(|e| e.to_string())?;
        *network_lock = Some(new_network);
    }
    let network = network_lock.as_ref().unwrap();
    
    let connection = network.connect(addr).await.map_err(|e| e.to_string())?;
    
    // Clone connection for receiver task
    let connection_for_receiver = connection.clone();
    
    // Create StreamManager for state (sending)
    let mut stream_manager = StreamManager::new(connection.clone());
    
    // Send Auth
    stream_manager.send_packet(Packet::Auth { password }).await.map_err(|e| e.to_string())?;
    
    // Wait for AuthResponse
    match stream_manager.accept_packet().await {
        Ok(Packet::AuthResponse { success }) => {
            if !success {
                return Err("Authentication failed".to_string());
            }
        }
        _ => return Err("Invalid auth response".to_string()),
    }

    *state.stream_manager.lock().await = Some(stream_manager);
    
    tokio::spawn(async move {
        let receiver_manager = StreamManager::new(connection_for_receiver);
        let mut input_engine = rd_core::input::InputEngine::new().expect("Failed to initialize InputEngine");
        loop {
            match receiver_manager.accept_packet().await {
                Ok(packet) => {
                    match packet {
                        Packet::VideoFrame(data) => {
                            // Emit event to frontend
                            app_handle.emit("video-frame", data).unwrap_or_else(|e| println!("Failed to emit event: {}", e));
                        }
                        Packet::InputEvent(event) => {
                             // Client shouldn't receive input events usually, unless bi-directional control?
                        }
                        Packet::FileChunk { name, offset, data, total_size } => {
                            // Simple file writing: Append to file in Downloads or Temp
                            // For PoC: Write to "received_<name>" in current dir
                            use std::io::Write;
                            let path = format!("received_{}", name);
                            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
                            // If offset is 0, truncate?
                            if offset == 0 {
                                file = std::fs::OpenOptions::new().create(true).write(true).truncate(true).open(&path).unwrap();
                            }
                            file.write_all(&data).unwrap();
                            println!("Received chunk for {}, offset {}", name, offset);
                            if offset + data.len() as u64 >= total_size {
                                println!("File transfer complete: {}", name);
                                app_handle.emit("file-received", name).unwrap();
                            }
                        }
                        Packet::ClipboardText(text) => {
                            println!("Received clipboard text: {}", text);
                            if let Ok(mut clipboard) = arboard::Clipboard::new() {
                                let _ = clipboard.set_text(text);
                            }
                        }
                        _ => {}
                    }
                }
                Err(e) => {
                    println!("Receive error: {}", e);
                    break;
                }
            }
        }
    });

    Ok("Connected".to_string())
}

#[tauri::command]
async fn send_input_event(event: rd_core::input::RemoteInputEvent, state: State<'_, AppState>) -> Result<(), String> {
    let mut sm_lock = state.stream_manager.lock().await;
    if let Some(manager) = sm_lock.as_mut() {
        let packet = Packet::InputEvent(event);
        manager.send_packet(packet).await.map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Err("Not connected".to_string())
    }
}

#[tauri::command]
async fn send_file_chunk(name: String, offset: u64, data: Vec<u8>, total_size: u64, state: State<'_, AppState>) -> Result<(), String> {
    let mut sm_lock = state.stream_manager.lock().await;
    if let Some(manager) = sm_lock.as_mut() {
        let packet = Packet::FileChunk { name, offset, data, total_size };
        manager.send_packet(packet).await.map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Err("Not connected".to_string())
    }
}

#[tauri::command]
async fn connect_signaling(server_url: String, my_id: String, state: State<'_, AppState>, app_handle: tauri::AppHandle) -> Result<(), String> {
    let client = rd_core::signaling::SignalingClient::connect(&server_url, my_id.clone()).await.map_err(|e| e.to_string())?;
    let (tx, mut rx) = client.split();
    
    *state.signaling_tx.lock().await = Some(tx.clone());
    
    // Spawn receiver task
    let state_clone = state.inner().clone(); // We can't clone State directly, need to pass relevant parts or clone Arc inside?
    // State is a wrapper around the struct. We can't easily pass State to spawned task.
    // But AppState fields are Arcs. We can clone them.
    let signaling_tx = state.signaling_tx.clone();
    // We might need network/stream_manager for handling offers?
    // For now, let's just emit events to frontend and let frontend drive the logic?
    // Or handle "Offer" here.
    
    tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            match msg {
                SignalMessage::Registered { id } => {
                    app_handle.emit("signaling-state", format!("Registered: {}", id)).unwrap();
                }
                SignalMessage::Forward { target_id, data } => {
                    if let Some(type_str) = data.get("type").and_then(|v| v.as_str()) {
                        if type_str == "OFFER" {
                            if let Some(ip) = data.get("ip").and_then(|v| v.as_str()) {
                                app_handle.emit("peer-offer", ip.to_string()).unwrap();
                            }
                        } else if type_str == "REQUEST" {
                             // target_id is the sender of the request (because Forward wraps it? No.)
                             // Wait, SignalMessage::Forward { target_id, data }
                             // In my server implementation:
                             // Server -> Target: Forward { target_id: SenderID, data }
                             // So `target_id` here IS the SenderID.
                             app_handle.emit("peer-request", target_id).unwrap();
                        }
                    }
                }
                SignalMessage::Error { message } => {
                    app_handle.emit("signaling-error", message).unwrap();
                }
                _ => {}
            }
        }
    });
    
    Ok(())
}

#[tauri::command]
async fn connect_to_peer_by_id(target_id: String, state: State<'_, AppState>) -> Result<(), String> {
    let tx_lock = state.signaling_tx.lock().await;
    if let Some(tx) = tx_lock.as_ref() {
        let payload = serde_json::json!({
            "type": "REQUEST"
        });
        let msg = SignalMessage::Forward { target_id, data: payload };
        tx.send(msg).await.map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Err("Not connected to signaling server".to_string())
    }
}

#[tauri::command]
async fn send_offer(target_id: String, my_ip: String, state: State<'_, AppState>) -> Result<(), String> {
    let tx_lock = state.signaling_tx.lock().await;
    if let Some(tx) = tx_lock.as_ref() {
        let payload = serde_json::json!({
            "type": "OFFER",
            "ip": my_ip
        });
        let msg = SignalMessage::Forward { target_id, data: payload };
        tx.send(msg).await.map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Err("Not connected to signaling server".to_string())
    }
}

#[tauri::command]
fn get_monitors() -> Result<Vec<MonitorInfo>, String> {
    CaptureEngine::get_monitor_list().map_err(|e| e.to_string())
}

#[tauri::command]
fn capture_screen(monitor_index: usize) -> Result<Vec<u8>, String> {
    println!("Capturing monitor index: {}", monitor_index);
    CaptureEngine::capture_screen_bytes(monitor_index).map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            network: Arc::new(AsyncMutex::new(None)),
            stream_manager: Arc::new(AsyncMutex::new(None)),
            signaling_tx: Arc::new(AsyncMutex::new(None)),
            password: Arc::new(AsyncMutex::new(String::new())),
        })
        .invoke_handler(tauri::generate_handler![capture_screen, get_monitors, start_server, connect_to_peer, send_input_event, connect_signaling, connect_to_peer_by_id, send_offer, send_file_chunk])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
