use std::path::PathBuf;

use tokio::task;

use super::{Bytes, Stream};
use crate::error::Error;

pub enum Input {
    Path(PathBuf),
    Bytes(Bytes),
    /// Plays while it is still being downloaded.
    Stream(Stream),
}

impl Input {
    pub async fn read(self) -> Result<Bytes, Error> {
        match self {
            Input::Bytes(bytes) => Ok(bytes),
            Input::Stream(stream) => stream.over().await.ok_or(Error::Interrupted),
            Input::Path(path) => task::spawn_blocking(move || {
                std::fs::read(&path)
                    .map(Bytes::from)
                    .map_err(|error| Error::Read {
                        path: path.display().to_string(),
                        message: error.to_string(),
                    })
            })
            .await
            .map_err(|error| Error::Task(error.to_string()))?,
        }
    }
}
