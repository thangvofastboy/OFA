//! The notes as files: reading a folder, and changing one note at a time.
use super::{Error, MAX_BODY, MAX_NOTES, MAX_TITLE};
use chrono::{DateTime, SecondsFormat, Utc};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

/// The largest note file read; a bigger file is not one of ours.
const MAX_FILE: u64 = MAX_BODY as u64 + 8 * 1024;
const LONGEST_ID: usize = 80;
/// Letters and digits kept from a title in its note's id.
const SLUG_CHARS: usize = 40;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Note,
    /// Text for an AI: kept to be sent to an agent again.
    Prompt,
    Task,
}

impl Kind {
    pub(crate) const ALL: [Self; 3] = [Self::Note, Self::Prompt, Self::Task];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Prompt => "prompt",
            Self::Task => "task",
        }
    }

    pub(crate) fn parse(text: &str) -> Result<Self, Error> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.name() == text.trim().to_ascii_lowercase())
            .ok_or_else(|| Error::UnknownKind(text.to_owned()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Note {
    /// The file's name without `.md`.
    pub(crate) id: String,
    pub(crate) kind: Kind,
    pub(crate) title: String,
    pub(crate) body: String,
    pub(crate) pinned: bool,
    /// Whether a task is finished.
    pub(crate) done: bool,
    pub(crate) updated: DateTime<Utc>,
}

/// Whether `id` names a note file safely: lowercase letters, digits and
/// dashes, so it can sit in a path and on a command line.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= LONGEST_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first line of `body` with Markdown heading marks dropped, for a note
/// that was written without a title.
fn first_line(body: &str) -> String {
    let line = body
        .lines()
        .map(|line| line.trim().trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    line.chars().take(MAX_TITLE).collect()
}

impl Note {
    /// Reads a note file. The header is optional: a file written by hand,
    /// without one, is a note whose title is its first line.
    fn parse(id: &str, text: &str, modified: SystemTime) -> Self {
        let text = text.replace("\r\n", "\n");
        let mut note = Self {
            id: id.to_owned(),
            kind: Kind::default(),
            title: String::new(),
            body: text.clone(),
            pinned: false,
            done: false,
            updated: modified.into(),
        };
        if let Some(rest) = text.strip_prefix("---\n")
            && let Some((header, body)) = rest
                .split_once("\n---\n")
                .or_else(|| rest.strip_suffix("\n---").map(|header| (header, "")))
        {
            note.body = body.strip_prefix('\n').unwrap_or(body).to_owned();
            for line in header.lines() {
                let Some((key, value)) = line.split_once(':') else {
                    continue;
                };
                let value = value.trim();
                match key.trim() {
                    "kind" => note.kind = Kind::parse(value).unwrap_or_default(),
                    "title" => note.title = one_line(value),
                    "pinned" => note.pinned = value == "true",
                    "done" => note.done = value == "true",
                    "updated" => {
                        if let Ok(at) = DateTime::parse_from_rfc3339(value) {
                            note.updated = at.with_timezone(&Utc);
                        }
                    }
                    _ => {}
                }
            }
        }
        if note.title.is_empty() {
            note.title = first_line(&note.body);
        }
        note
    }

    fn render(&self) -> String {
        format!(
            "---\nkind: {}\ntitle: {}\npinned: {}\ndone: {}\nupdated: {}\n---\n\n{}",
            self.kind.name(),
            one_line(&self.title),
            self.pinned,
            self.done,
            self.updated.to_rfc3339_opts(SecondsFormat::Secs, true),
            self.body.trim_end_matches('\n'),
        ) + "\n"
    }

    /// Whether every word of `query` is in the title, text or kind.
    pub(crate) fn matches(&self, query: &str) -> bool {
        let haystack = format!("{} {} {}", self.title, self.body, self.kind.name()).to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|word| haystack.contains(word))
    }

    /// The first line of the text after the title, for a list row.
    pub(crate) fn preview(&self) -> String {
        let line = self
            .body
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && one_line(line.trim_start_matches('#')) != self.title)
            .unwrap_or_default();
        line.chars().take(100).collect()
    }

    fn check(&mut self) -> Result<(), Error> {
        self.body = self.body.replace("\r\n", "\n");
        self.title = one_line(&self.title);
        if self.title.is_empty() {
            self.title = first_line(&self.body);
        }
        if self.title.is_empty() && self.body.trim().is_empty() {
            return Err(Error::Empty);
        }
        if self.title.chars().count() > MAX_TITLE {
            return Err(Error::TitleTooLong { max: MAX_TITLE });
        }
        if self.body.len() > MAX_BODY {
            return Err(Error::BodyTooLong { max: MAX_BODY });
        }
        Ok(())
    }
}

/// The time a note is stamped with: whole seconds, the precision the file
/// keeps, so a note read back is equal to the one written.
fn stamp() -> DateTime<Utc> {
    DateTime::from_timestamp(Utc::now().timestamp(), 0).unwrap_or_default()
}

/// The id for a new note: its title's letters and digits, then a short
/// random part so two notes never share a file.
fn new_id(kind: Kind, title: &str) -> String {
    let mut slug = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= SLUG_CHARS {
            break;
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { kind.name() } else { slug };
    let random = uuid::Uuid::new_v4().simple().to_string();
    format!("{slug}-{}", &random[..6])
}

/// A folder of notes.
#[derive(Clone, Debug)]
pub(crate) struct Library {
    dir: PathBuf,
}

impl Library {
    pub(crate) fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The notebook beside the app's config.
    pub(crate) fn open() -> Result<Self, Error> {
        let config = crate::config::Config::path().map_err(|_| Error::NoFolder)?;
        let parent = config.parent().ok_or(Error::NoFolder)?;
        Ok(Self::at(parent.join("notebook")))
    }

    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    fn file(&self, id: &str) -> Result<PathBuf, Error> {
        if !valid_id(id) {
            return Err(Error::InvalidId(id.to_owned()));
        }
        Ok(self.dir.join(format!("{id}.md")))
    }

    /// The file of an existing note, to open in an editor.
    pub(crate) fn path_of(&self, id: &str) -> Result<PathBuf, Error> {
        let path = self.file(id)?;
        if path.is_file() {
            Ok(path)
        } else {
            Err(Error::NotFound { id: id.to_owned() })
        }
    }

    fn read(&self, id: &str, path: &Path) -> Result<Note, Error> {
        let read_error = |source| Error::Read {
            path: path.to_owned(),
            source,
        };
        let metadata = fs::metadata(path).map_err(read_error)?;
        if metadata.len() > MAX_FILE {
            return Err(read_error(io::Error::other("the file is too large")));
        }
        let text = fs::read_to_string(path).map_err(read_error)?;
        Ok(Note::parse(
            id,
            &text,
            metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        ))
    }

    /// Every note: pinned first, then the most recently changed. A file that
    /// cannot be read or is not named like a note is left out.
    pub(crate) fn list(&self) -> Result<Vec<Note>, Error> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(Error::Read {
                    path: self.dir.clone(),
                    source,
                });
            }
        };
        let mut notes: Vec<Note> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                let id = path.file_name()?.to_str()?.strip_suffix(".md")?.to_owned();
                valid_id(&id).then(|| self.read(&id, &path).ok()).flatten()
            })
            .collect();
        notes.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(b.updated.cmp(&a.updated))
                .then(a.id.cmp(&b.id))
        });
        // Cut after sorting: directory order is arbitrary, so cutting first
        // could drop the pinned or newest notes.
        notes.truncate(MAX_NOTES);
        Ok(notes)
    }

    pub(crate) fn get(&self, id: &str) -> Result<Note, Error> {
        let path = self.path_of(id)?;
        self.read(id, &path)
    }

    /// Writes a new note under a fresh id, never over another.
    pub(crate) fn create(&self, kind: Kind, title: &str, body: &str) -> Result<Note, Error> {
        let mut note = Note {
            id: String::new(),
            kind,
            title: title.to_owned(),
            body: body.to_owned(),
            pinned: false,
            done: false,
            updated: stamp(),
        };
        note.check()?;
        note.id = new_id(kind, &note.title);
        self.write(&note)?;
        Ok(note)
    }

    /// Loads note `id`, applies `change`, stamps the time, and saves it.
    pub(crate) fn edit(&self, id: &str, change: impl FnOnce(&mut Note)) -> Result<Note, Error> {
        let mut note = self.get(id)?;
        change(&mut note);
        note.check()?;
        note.updated = stamp();
        self.write(&note)?;
        Ok(note)
    }

    pub(crate) fn delete(&self, id: &str) -> Result<(), Error> {
        let path = self.path_of(id)?;
        fs::remove_file(&path).map_err(|source| Error::Write { path, source })
    }

    fn write(&self, note: &Note) -> Result<(), Error> {
        let path = self.file(&note.id)?;
        let failed = |source| Error::Write {
            path: path.clone(),
            source,
        };
        fs::create_dir_all(&self.dir).map_err(failed)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.dir).map_err(failed)?;
        file.write_all(note.render().as_bytes()).map_err(failed)?;
        file.persist(&path).map_err(|error| failed(error.error))?;
        Ok(())
    }
}
