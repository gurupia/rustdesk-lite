use anyhow::Result;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::protocol::Message};
use url::Url;

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "type", content = "payload")]
pub enum SignalMessage {
    Register { id: String },
    Registered { id: String },
    Connect { target_id: String },
    Forward { target_id: String, data: serde_json::Value },
    Error { message: String },
}

pub struct SignalingClient {
    tx: mpsc::Sender<SignalMessage>,
    rx: mpsc::Receiver<SignalMessage>,
}

impl SignalingClient {
    pub async fn connect(server_url: &str, my_id: String) -> Result<Self> {
        let (ws_stream, _) = connect_async(Url::parse(server_url)?).await?;
        let (mut write, mut read) = ws_stream.split();
        let (tx_out, mut rx_out) = mpsc::channel::<SignalMessage>(100);
        let (tx_in, rx_in) = mpsc::channel::<SignalMessage>(100);

        // Register immediately
        let register_msg = SignalMessage::Register { id: my_id.clone() };
        write.send(Message::Text(serde_json::to_string(&register_msg)?)).await?;

        // Send loop
        tokio::spawn(async move {
            while let Some(msg) = rx_out.recv().await {
                let text = serde_json::to_string(&msg).unwrap();
                if write.send(Message::Text(text)).await.is_err() {
                    break;
                }
            }
        });

        // Receive loop
        tokio::spawn(async move {
            while let Some(Ok(msg)) = read.next().await {
                if let Message::Text(text) = msg {
                    if let Ok(signal) = serde_json::from_str::<SignalMessage>(&text) {
                        if tx_in.send(signal).await.is_err() {
                            break;
                        }
                    }
                }
            }
        });

        Ok(Self { tx: tx_out, rx: rx_in })
    }

    pub async fn send(&self, msg: SignalMessage) -> Result<()> {
        self.tx.send(msg).await.map_err(|_| anyhow::anyhow!("Send failed"))?;
        Ok(())
    }

    pub async fn recv(&mut self) -> Option<SignalMessage> {
        self.rx.recv().await
    }

    pub fn split(self) -> (mpsc::Sender<SignalMessage>, mpsc::Receiver<SignalMessage>) {
        (self.tx, self.rx)
    }
}
