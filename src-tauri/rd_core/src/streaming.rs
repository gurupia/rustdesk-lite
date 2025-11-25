use anyhow::Result;
use quinn::Connection;
use serde::{Serialize, Deserialize};
use tokio::io::{AsyncWriteExt, AsyncReadExt};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum Packet {
    VideoFrame(Vec<u8>),
    InputEvent(crate::input::RemoteInputEvent),
    Auth { password: String },
    AuthResponse { success: bool },
    FileChunk { name: String, offset: u64, data: Vec<u8>, total_size: u64 },
    ClipboardText(String),
}

pub struct StreamManager {
    pub connection: Connection,
}

impl StreamManager {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }

    pub async fn send_packet(&self, packet: Packet) -> Result<()> {
        let mut send = self.connection.open_uni().await?;
        let data = bincode::serialize(&packet)?;
        send.write_all(&data).await?;
        send.finish()?;
        Ok(())
    }

    pub async fn accept_packet(&self) -> Result<Packet> {
        let mut recv = self.connection.accept_uni().await?;
        // Limit packet size to 10MB to prevent OOM attacks
        let buf = recv.read_to_end(10 * 1024 * 1024).await?;
        let packet = bincode::deserialize(&buf)?;
        Ok(packet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_packet_serialization() {
        let packet = Packet::Auth { password: "test".to_string() };
        let serialized = bincode::serialize(&packet).unwrap();
        let deserialized: Packet = bincode::deserialize(&serialized).unwrap();
        
        match deserialized {
            Packet::Auth { password } => assert_eq!(password, "test"),
            _ => panic!("Wrong packet type"),
        }
    }
}
