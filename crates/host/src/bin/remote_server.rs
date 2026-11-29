use anyhow::Result;
use host::{decode_rpc_frame, encode_rpc_frame, handle_rpc_request, RemoteRpcRequest};
use std::io::{self, BufRead, Write};

fn main() -> Result<()> {
    if std::env::args().any(|a| a == "--version") {
        println!("nakroth-remote-server {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let req: RemoteRpcRequest = decode_rpc_frame(&line)?;
        let resp = handle_rpc_request(req);
        let framed = encode_rpc_frame(&resp)?;
        stdout.write_all(framed.as_bytes())?;
        stdout.flush()?;
    }
    Ok(())
}
