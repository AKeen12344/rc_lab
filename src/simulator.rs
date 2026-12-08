//! Optional simulator transport. Uses Berkeley sockets through Rust's std::net.
//!
//! Important: QSPICE is not assumed to expose this custom JSON-lines protocol
//! natively. A local adapter/bridge must be configured in the simulator or
//! supplied by the user. The GUI's analytical calculation remains functional
//! without a simulator.

use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

#[derive(Debug, Clone, Serialize)]
pub struct SimulationRequest {
    pub command: String,
    pub frequency_start_hz: f64,
    pub frequency_stop_hz: f64,
    pub points_per_decade: u32,
    pub resistance_ohm: f64,
    pub capacitance_f: f64,
    pub input_voltage_rms: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SimulationPoint {
    pub frequency_hz: f64,
    pub gain_db: f64,
    pub phase_deg: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SimulationResponse {
    pub status: String,
    #[serde(default)]
    pub points: Vec<SimulationPoint>,
    #[serde(default)]
    pub message: Option<String>,
}

/// Send one JSON request line and read one JSON response line.
pub fn request_sweep(
    address: SocketAddr,
    request: &SimulationRequest,
) -> Result<SimulationResponse, String> {
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(3))
        .map_err(|e| format!("Simulator bridge connection failed: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(15)))
        .map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(|e| e.to_string())?;

    let payload = serde_json::to_vec(request).map_err(|e| e.to_string())?;
    stream.write_all(&payload).map_err(|e| e.to_string())?;
    stream.write_all(b"\n").map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| e.to_string())?;
    if line.is_empty() {
        return Err("Simulator bridge closed without returning a response.".into());
    }
    let response: SimulationResponse =
        serde_json::from_str(&line).map_err(|e| format!("Invalid bridge response: {e}"))?;
    if response.status != "ok" {
        return Err(response.message.unwrap_or_else(|| "Simulator reported an error.".into()));
    }
    Ok(response)
}
