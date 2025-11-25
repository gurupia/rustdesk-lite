use axum::{
    extract::{ws::{Message, WebSocket, WebSocketUpgrade}, State},
    response::IntoResponse,
    routing::get,
    Router,
};
use futures::{sink::SinkExt, stream::StreamExt};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, net::SocketAddr};
use dashmap::DashMap;
use tokio::sync::mpsc;
use tracing::{info, warn, error};

// Peer ID type
type PeerId = String;

// Message sent between peers via signaling server
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type", content = "payload")]
enum SignalMessage {
    // Register with the server
    Register { id: PeerId },
    // Register success
    Registered { id: PeerId },
    // Connect to another peer
    Connect { target_id: PeerId },
    // Forward a message to a peer
    Forward { target_id: PeerId, data: serde_json::Value },
    // Error message
    Error { message: String },
}

// State shared across the server
struct AppState {
    // Map PeerId to a sender channel to push messages to that peer's websocket loop
    peers: DashMap<PeerId, mpsc::Sender<Message>>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter("debug,signaling_server=debug")
        .init();

    let state = Arc::new(AppState {
        peers: DashMap::new(),
    });

    let app = Router::new()
        .route("/ws", get(ws_handler))
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 3000));
    info!("Signaling server listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(|socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: Arc<AppState>) {
    let (mut sender, mut receiver) = socket.split();
    let (tx, mut rx) = mpsc::channel::<Message>(100);

    // Task to send messages from channel to websocket
    let mut send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if sender.send(msg).await.is_err() {
                break;
            }
        }
    });

    let mut my_id: Option<PeerId> = None;

    // Loop to receive messages from websocket
    while let Some(Ok(msg)) = receiver.next().await {
        if let Message::Text(text) = msg {
            if let Ok(signal) = serde_json::from_str::<SignalMessage>(&text) {
                match signal {
                    SignalMessage::Register { id } => {
                        info!("Peer registered: {}", id);
                        state.peers.insert(id.clone(), tx.clone());
                        my_id = Some(id.clone());
                        
                        // Send confirmation
                        let response = SignalMessage::Registered { id };
                        let _ = tx.send(Message::Text(serde_json::to_string(&response).unwrap())).await;
                    }
                    SignalMessage::Connect { target_id } => {
                        // Just forward this as a "Connect" request? 
                        // Or maybe the client sends "Forward" with "Offer"?
                        // For now, let's just support generic Forwarding.
                        info!("Connect request to {}", target_id);
                    }
                    SignalMessage::Forward { target_id, data } => {
                        if let Some(peer_tx) = state.peers.get(&target_id) {
                            // Wrap data in a Forward message from sender
                            // But actually, we just want to pass the payload?
                            // Let's define a protocol.
                            // Sender -> Server: Forward { target_id, data: "Hello" }
                            // Server -> Target: Forward { target_id: SenderID, data: "Hello" }
                            
                            if let Some(sender_id) = &my_id {
                                let forward_msg = SignalMessage::Forward {
                                    target_id: sender_id.clone(), // From whom
                                    data,
                                };
                                let _ = peer_tx.send(Message::Text(serde_json::to_string(&forward_msg).unwrap())).await;
                            }
                        } else {
                            let _ = tx.send(Message::Text(serde_json::to_string(&SignalMessage::Error { 
                                message: format!("Peer {} not found", target_id) 
                            }).unwrap())).await;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    // Cleanup
    if let Some(id) = my_id {
        info!("Peer disconnected: {}", id);
        state.peers.remove(&id);
    }
    send_task.abort();
}
