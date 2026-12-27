//! One row of the phone API's route table: a path pattern, its method, and
//! the two policy columns every route declares. A `{name}` segment of a
//! pattern stands for one path segment, empty or not, so the handler still
//! judges an odd id itself, as it did before the table.
use super::Method;

/// Whether a route answers while the computer waits for its user to log in.
/// Nothing reads it yet: the headless launch applies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::remote) enum PreLogin {
    /// Answers before login: reads, terminal typing and dispatch.
    Allow,
    /// Answers before login only to a pairing code issued over SSH.
    AllowSshCode,
    /// Waits for login, the default.
    Refuse,
}

/// Which paired devices a route answers. Nothing reads it yet: every device
/// counts as approved until devices carry the bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::remote) enum Approval {
    /// Any paired device, approved or not.
    Any,
    /// Only a device approved at the computer.
    ApprovedOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::remote) struct RouteSpec {
    pub(in crate::remote) approval: Approval,
    pub(in crate::remote) method: Method,
    pub(in crate::remote) path: &'static str,
    pub(in crate::remote) pre_login: PreLogin,
}

impl RouteSpec {
    /// A read: any device, refused before login unless marked.
    pub(in crate::remote) const fn get(path: &'static str) -> Self {
        Self {
            approval: Approval::Any,
            method: Method::Get,
            path,
            pre_login: PreLogin::Refuse,
        }
    }

    /// A write: approved devices only and refused before login unless marked.
    pub(in crate::remote) const fn post(path: &'static str) -> Self {
        Self {
            approval: Approval::ApprovedOnly,
            method: Method::Post,
            path,
            pre_login: PreLogin::Refuse,
        }
    }

    /// The strictest policy, for `path` asked with a `method` no row has:
    /// approved devices only, refused before login.
    pub(in crate::remote) const fn strictest(path: &'static str, method: Method) -> Self {
        Self {
            approval: Approval::ApprovedOnly,
            method,
            path,
            pre_login: PreLogin::Refuse,
        }
    }

    /// The same route answering any paired device.
    pub(in crate::remote) const fn any_device(self) -> Self {
        Self {
            approval: Approval::Any,
            ..self
        }
    }

    /// The same route answering before login as `pre_login` says.
    pub(in crate::remote) const fn before_login(self, pre_login: PreLogin) -> Self {
        Self { pre_login, ..self }
    }

    /// The segment `path` holds at this pattern's `{name}`, `Some(None)` for a
    /// pattern without one, or `None` when `path` is not this route's.
    pub(in crate::remote) fn capture<'a>(&self, path: &'a str) -> Option<Option<&'a str>> {
        let mut captured = None;
        let mut want = self.path.split('/');
        let mut got = path.split('/');
        loop {
            match (want.next(), got.next()) {
                (None, None) => return Some(captured),
                (Some(pattern), Some(segment)) if is_param(pattern) => captured = Some(segment),
                (Some(pattern), Some(segment)) if pattern == segment => {}
                _ => return None,
            }
        }
    }
}

/// Whether a pattern segment is a `{name}` placeholder.
pub(in crate::remote) fn is_param(segment: &str) -> bool {
    segment.len() > 2 && segment.starts_with('{') && segment.ends_with('}')
}
