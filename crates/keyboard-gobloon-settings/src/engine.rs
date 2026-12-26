//! llama.cpp's server as a helper process that only this user's Keyboard Gobloon reaches: this
//! computer's address, a random port and key.

use std::hash::{BuildHasher, RandomState};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;

use kbg_platform::Helper;

use crate::download;

/// Tokens for the text and its result together.
const CONTEXT: &str = "8192";

/// Where the engine listens, and the key it asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    port: u16,
    pub key: String,
}

impl Address {
    pub fn new() -> Option<Self> {
        // A free port: the listener is gone before the engine takes it.
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .ok()?
            .port();
        // Other programs on this computer must not read what is being edited. RandomState takes
        // its keys from the system's random numbers.
        let random = || RandomState::new().hash_one(port);
        Some(Self {
            port,
            key: format!("{:016x}{:016x}", random(), random()),
        })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    pub fn to_text(&self) -> String {
        format!("{}\n{}", self.port, self.key)
    }

    pub fn parse(text: &str) -> Option<Self> {
        let (port, key) = text.split_once('\n')?;
        let key = key.trim();
        (key.len() == 32).then_some(Self {
            port: port.trim().parse().ok()?,
            key: key.into(),
        })
    }
}

/// The running server; it ends when this is dropped.
pub struct Engine {
    helper: Helper,
    dir: PathBuf,
    address: Address,
    /// On the graphics card.
    gpu: bool,
}

fn start(dir: &Path, address: &Address, gpu: bool) -> Option<Helper> {
    let mut command = Command::new(download::engine(dir));
    command
        .arg("-m")
        .arg(download::model(dir))
        .args(["--host", "127.0.0.1", "--port", &address.port.to_string()])
        .args(["-c", CONTEXT, "-np", "1"])
        .args(["--no-ui", "--no-slots", "--offline"])
        // Not on the command line, which other programs can read.
        .env("LLAMA_API_KEY", &address.key);
    if gpu {
        // As much of the model as fits; without a card that works it takes the processor.
        command.env("GGML_BACKEND_PATH", download::gpu_library(dir));
    } else {
        command.args(["-ngl", "0"]);
    }
    Helper::start(command).ok()
}

impl Engine {
    /// Starts loading the downloaded model of the data folder `dir`; `None` when that fails.
    pub fn start(dir: &Path, address: &Address, gpu: bool) -> Option<Self> {
        Some(Self {
            helper: start(dir, address, gpu)?,
            dir: dir.into(),
            address: address.clone(),
            gpu,
        })
    }

    /// Whether it runs. One that a graphics driver ended starts again on the processor.
    pub fn tend(&mut self) -> bool {
        if self.helper.running() {
            return true;
        }
        if !self.gpu {
            return false;
        }
        self.gpu = false;
        let Some(helper) = start(&self.dir, &self.address, false) else {
            return false;
        };
        self.helper = helper;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_survives_its_file() {
        let address = Address::new().unwrap();
        assert_eq!(address.key.len(), 32);
        assert_ne!(address.key, Address::new().unwrap().key);
        assert_eq!(Address::parse(&address.to_text()), Some(address));
        for broken in [
            "",
            "80",
            "80\nshort",
            "port\n0123456789abcdef0123456789abcdef",
        ] {
            assert_eq!(Address::parse(broken), None, "{broken}");
        }
    }
}
