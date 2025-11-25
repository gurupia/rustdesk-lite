import { useState, useRef, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import "./App.css";

interface MonitorInfo {
  id: number;
  name: string;
  width: number;
  height: number;
}

function App() {
  const [mode, setMode] = useState<"home" | "host" | "client">("home");
  const [port, setPort] = useState("8080");
  const [peerIp, setPeerIp] = useState("127.0.0.1:8080");
  const [status, setStatus] = useState("");
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [selectedMonitor, setSelectedMonitor] = useState<number>(0);
  const canvasRef = useRef<HTMLCanvasElement>(null);

  // Signaling State
  const [signalingUrl, setSignalingUrl] = useState("ws://localhost:3000/ws");
  const [myId, setMyId] = useState("user-" + Math.floor(Math.random() * 1000));
  const [targetId, setTargetId] = useState("");
  const [signalingStatus, setSignalingStatus] = useState("Disconnected");

  // Password State
  const [password, setPassword] = useState("");
  const [inputPassword, setInputPassword] = useState("");

  useEffect(() => {
    invoke<MonitorInfo[]>("get_monitors")
      .then(setMonitors)
      .catch(console.error);

    const unlistenSignalingState = import("@tauri-apps/api/event").then(({ listen }) => {
      return listen<string>("signaling-state", (event) => {
        setSignalingStatus(event.payload);
      });
    });

    const unlistenSignalingError = import("@tauri-apps/api/event").then(({ listen }) => {
      return listen<string>("signaling-error", (event) => {
        setSignalingStatus("Error: " + event.payload);
      });
    });

    const unlistenPeerOffer = import("@tauri-apps/api/event").then(({ listen }) => {
      return listen<string>("peer-offer", (event) => {
        const ip = event.payload;
        setStatus(`Received offer from ${ip}, connecting...`);
        invoke("connect_to_peer", { ip, password: "" }).then(() => { // TODO: Handle password for ID connection?
          // For ID connection, we might need to prompt for password or handle it differently.
          // For now, assume empty or handle later.
          setMode("client");
          setStatus("Connected via ID");
        }).catch((e) => setStatus("Connection failed: " + e));
      });
    });

    const unlistenPeerRequest = import("@tauri-apps/api/event").then(({ listen }) => {
      return listen<string>("peer-request", (event) => {
        const requesterId = event.payload;
        const myIp = "127.0.0.1:8080";
        invoke("send_offer", { targetId: requesterId, myIp }).catch(console.error);
        setStatus(`Sent offer to ${requesterId}`);
      });
    });

    return () => {
      unlistenSignalingState.then(f => f());
      unlistenSignalingError.then(f => f());
      unlistenPeerOffer.then(f => f());
      unlistenPeerRequest.then(f => f());
    };
  }, []);

  useEffect(() => {
    if (mode === "client") {
      const unlisten = import("@tauri-apps/api/event").then(({ listen }) => {
        return listen<number[]>("video-frame", (event) => {
          const imageBytes = event.payload;
          const blob = new Blob([new Uint8Array(imageBytes)], { type: "image/jpeg" });
          const url = URL.createObjectURL(blob);
          const img = new Image();
          img.onload = () => {
            const canvas = canvasRef.current;
            if (canvas) {
              if (canvas.width !== img.width) canvas.width = img.width;
              if (canvas.height !== img.height) canvas.height = img.height;
              const ctx = canvas.getContext("2d");
              ctx?.drawImage(img, 0, 0);
            }
            URL.revokeObjectURL(url);
          };
          img.src = url;
        });
      });
      return () => {
        unlisten.then(f => f());
      };
    }
  }, [mode]);

  const startHost = async () => {
    try {
      const msg = await invoke("start_server", { port: Number(port) });
      const match = (msg as string).match(/Password: (\d+)/);
      if (match) {
        setPassword(match[1]);
      }
      setStatus(msg as string);
      setMode("host");
    } catch (e) {
      setStatus("Error: " + e);
    }
  };

  const connectClient = async () => {
    try {
      const msg = await invoke("connect_to_peer", { ip: peerIp, password: inputPassword });
      setStatus(msg as string);
      setMode("client");
    } catch (e) {
      setStatus("Error: " + e);
    }
  };

  const connectSignaling = async () => {
    try {
      await invoke("connect_signaling", { serverUrl: signalingUrl, myId });
      setSignalingStatus("Connecting...");
    } catch (e) {
      setSignalingStatus("Error: " + e);
    }
  };

  const connectToPeerById = async () => {
    try {
      await invoke("connect_to_peer_by_id", { targetId });
      setStatus("Requesting connection to " + targetId);
    } catch (e) {
      setStatus("Error: " + e);
    }
  };

  const handleMouseMove = (e: React.MouseEvent) => {
    if (mode !== "client") return;
    const rect = canvasRef.current?.getBoundingClientRect();
    if (rect) {
      const x = Math.round(e.clientX - rect.left);
      const y = Math.round(e.clientY - rect.top);
      invoke("send_input_event", { event: { MouseMove: { x, y } } }).catch(console.error);
    }
  };

  const handleMouseDown = (e: React.MouseEvent) => {
    if (mode !== "client") return;
    let button = "Left";
    if (e.button === 1) button = "Middle";
    if (e.button === 2) button = "Right";
    invoke("send_input_event", { event: { MouseDown: { button: { [button]: null } } } }).catch(console.error);
  };

  const handleMouseUp = (e: React.MouseEvent) => {
    if (mode !== "client") return;
    let button = "Left";
    if (e.button === 1) button = "Middle";
    if (e.button === 2) button = "Right";
    invoke("send_input_event", { event: { MouseUp: { button: { [button]: null } } } }).catch(console.error);
  };

  useEffect(() => {
    if (mode !== "client") return;
    const handleKeyDown = (e: KeyboardEvent) => {
      invoke("send_input_event", { event: { KeyDown: { key: e.key } } }).catch(console.error);
    };
    const handleKeyUp = (e: KeyboardEvent) => {
      invoke("send_input_event", { event: { KeyUp: { key: e.key } } }).catch(console.error);
    };
    window.addEventListener("keydown", handleKeyDown);
    window.addEventListener("keyup", handleKeyUp);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("keyup", handleKeyUp);
    };
  }, [mode]);

  if (mode === "home") {
    return (
      <div className="container">
        <h1>RustDesk-Lite</h1>

        <div style={{ marginBottom: "20px", borderBottom: "1px solid #ccc", paddingBottom: "20px" }}>
          <h2>Direct Connection</h2>
          <div style={{ marginBottom: "10px" }}>
            <input value={port} onChange={e => setPort(e.target.value)} placeholder="Port" style={{ width: "80px", marginRight: "10px" }} />
            <button onClick={startHost}>Start Host</button>
          </div>
          <div>
            <input value={peerIp} onChange={e => setPeerIp(e.target.value)} placeholder="IP:Port" style={{ width: "200px", marginRight: "10px" }} />
            <input value={inputPassword} onChange={e => setInputPassword(e.target.value)} placeholder="Password" style={{ width: "100px", marginRight: "10px" }} />
            <button onClick={connectClient}>Connect Direct</button>
          </div>
        </div>

        <div style={{ marginBottom: "20px" }}>
          <h2>ID Connection (Signaling)</h2>
          <div style={{ marginBottom: "10px" }}>
            <input value={signalingUrl} onChange={e => setSignalingUrl(e.target.value)} placeholder="Signaling URL" style={{ width: "250px", marginRight: "10px" }} />
            <input value={myId} onChange={e => setMyId(e.target.value)} placeholder="My ID" style={{ width: "100px", marginRight: "10px" }} />
            <button onClick={connectSignaling}>Register</button>
            <span style={{ marginLeft: "10px" }}>Status: {signalingStatus}</span>
          </div>
          <div>
            <input value={targetId} onChange={e => setTargetId(e.target.value)} placeholder="Target Peer ID" style={{ width: "150px", marginRight: "10px" }} />
            <button onClick={connectToPeerById}>Connect to ID</button>
          </div>
        </div>

        <p>{status}</p>
      </div>
    );
  }

  const handleFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    if (e.target.files && e.target.files.length > 0) {
      const file = e.target.files[0];
      const chunkSize = 1024 * 1024; // 1MB
      let offset = 0;
      const totalSize = file.size;

      setStatus(`Sending file: ${file.name}...`);

      while (offset < totalSize) {
        const slice = file.slice(offset, offset + chunkSize);
        const buffer = await slice.arrayBuffer();
        const data = Array.from(new Uint8Array(buffer));

        await invoke("send_file_chunk", {
          name: file.name,
          offset,
          data,
          totalSize
        });

        offset += chunkSize;
        setStatus(`Sending file: ${Math.round(offset / totalSize * 100)}%`);
      }
      setStatus(`File sent: ${file.name}`);
    }
  };

  return (
    <div className="container">
      <h1>{mode === "host" ? "Host Mode (Sharing)" : "Client Mode (Viewing)"}</h1>
      {mode === "host" && <h3>Password: {password}</h3>}
      <button onClick={() => setMode("home")}>Back</button>
      <p>{status}</p>

      <div style={{ margin: "10px 0" }}>
        <input type="file" onChange={handleFileChange} />
      </div>

      {mode === "host" && (
        <div className="row" style={{ gap: "10px", marginBottom: "10px" }}>
          <select
            value={selectedMonitor}
            onChange={(e) => {
              setSelectedMonitor(Number(e.target.value));
            }}
          >
            {monitors.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name} ({m.width}x{m.height})
              </option>
            ))}
          </select>
          <p>Sharing Monitor {selectedMonitor}...</p>
        </div>
      )}
      <div>
        <canvas
          ref={canvasRef}
          style={{ maxWidth: "100%", border: "1px solid #ccc", cursor: mode === "client" ? "none" : "default" }}
          onMouseMove={handleMouseMove}
          onMouseDown={handleMouseDown}
          onMouseUp={handleMouseUp}
          onContextMenu={(e) => e.preventDefault()}
        />
      </div>
    </div>
  );
}

export default App;
