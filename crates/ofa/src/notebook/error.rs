use std::{io, path::PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the notebook folder could not be located")]
    NoFolder,
    #[error("note {id:?} does not exist")]
    NotFound { id: String },
    #[error("a note's title has at most {max} characters")]
    TitleTooLong { max: usize },
    #[error("a note needs a title or some text")]
    Empty,
    #[error("a note's text has at most {max} bytes")]
    BodyTooLong { max: usize },
    #[error("{0:?} is not a note kind: note, prompt or task")]
    UnknownKind(String),
    #[error("{0:?} is not a note id")]
    InvalidId(String),
    #[error("could not read {path}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not write {path}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}
