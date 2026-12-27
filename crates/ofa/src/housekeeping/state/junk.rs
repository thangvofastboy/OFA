//! Junk process clean up's consent, kept beside the file clean up's and in
//! the same file, so both follow the same rules: a scope acts only when its
//! config flag is on and it is armed, any turn-off disarms it, and a phone
//! skips its confirm only with its own stamp. Stopping Docker containers is
//! confirmed in Settings only, like SSH devices.
use super::{Consent, Error, Granter, PhoneTurnOn, State};
use crate::config::JunkScopes;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// A junk process clean up the user confirms on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JunkScope {
    // keep-sorted start
    /// Also stop Docker containers no open project uses; Settings only.
    Docker,
    Schedule,
    // keep-sorted end
}

impl JunkScope {
    const ALL: &[Self] = &[Self::Docker, Self::Schedule];

    fn of(self, scopes: JunkScopes) -> bool {
        match self {
            Self::Docker => scopes.docker,
            Self::Schedule => scopes.schedule,
        }
    }
}

/// The junk scopes for which `has` holds.
fn scopes_where(has: impl Fn(JunkScope) -> bool) -> JunkScopes {
    JunkScopes {
        docker: has(JunkScope::Docker),
        schedule: has(JunkScope::Schedule),
    }
}

/// The junk process clean up's consent, per scope.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct JunkConsent {
    /// Settings only: a phone never confirms it.
    pub(crate) docker: Consent,
    pub(crate) schedule: Consent,
}

impl JunkConsent {
    fn get(&self, scope: JunkScope) -> &Consent {
        match scope {
            JunkScope::Docker => &self.docker,
            JunkScope::Schedule => &self.schedule,
        }
    }

    fn get_mut(&mut self, scope: JunkScope) -> &mut Consent {
        match scope {
            JunkScope::Docker => &mut self.docker,
            JunkScope::Schedule => &mut self.schedule,
        }
    }

    /// Keeps each scope's newest phone stamps.
    pub(super) fn cap_phones(&mut self) {
        for scope in JunkScope::ALL {
            self.get_mut(*scope).cap_phones();
        }
    }
}

impl State {
    /// The junk scopes that act: on in `scopes`, the effective config, and
    /// armed. Docker stopping acts only beside an active schedule.
    pub(crate) fn junk_active(&self, scopes: JunkScopes) -> JunkScopes {
        let armed = |scope: JunkScope| scope.of(scopes) && self.consent.processes.get(scope).armed;
        let schedule = armed(JunkScope::Schedule);
        JunkScopes {
            docker: schedule && armed(JunkScope::Docker),
            schedule,
        }
    }

    /// The junk scopes on in the config but not confirmed, which do nothing.
    pub(crate) fn junk_not_confirmed(&self, scopes: JunkScopes) -> JunkScopes {
        scopes_where(|scope| scope.of(scopes) && !self.consent.processes.get(scope).armed)
    }

    /// What Settings asks to confirm when the effective config goes from
    /// `before` to `after`: every junk scope the change turns on, and every
    /// one on afterwards that is not armed.
    pub(crate) fn junk_to_confirm(&self, before: JunkScopes, after: JunkScopes) -> JunkScopes {
        let newly = after.newly_on(before);
        let unarmed = self.junk_not_confirmed(after);
        scopes_where(|scope| scope.of(newly) || scope.of(unarmed))
    }

    /// `granter` confirmed `scope`: stamped and armed. A phone never
    /// confirms Docker stopping, and is refused before anything changes.
    pub(crate) fn grant_junk(
        &mut self,
        scope: JunkScope,
        granter: &Granter,
        now: DateTime<Utc>,
    ) -> Result<(), Error> {
        if scope == JunkScope::Docker && matches!(granter, Granter::Phone(_)) {
            return Err(Error::DockerSettingsOnly);
        }
        self.consent.processes.get_mut(scope).stamp(granter, now);
        Ok(())
    }

    /// A phone, by its `Device.id`, turns `scope` on: armed at once when
    /// that phone confirmed it before, otherwise it confirms first. Another
    /// phone's stamp, Settings', or the file clean up's does not count.
    pub(crate) fn phone_turn_on_junk(
        &mut self,
        scope: JunkScope,
        device: &str,
    ) -> Result<PhoneTurnOn, Error> {
        if scope == JunkScope::Docker {
            return Err(Error::DockerSettingsOnly);
        }
        Ok(self.consent.processes.get_mut(scope).phone_turn_on(device))
    }

    /// Disarms every junk scope off in `scopes`, the effective config,
    /// keeping its stamps. Docker stopping counts as off whenever the
    /// schedule is, so scopes that say Docker without the schedule never
    /// leave it armed. Returns whether anything changed.
    pub(crate) fn follow_junk_config(&mut self, scopes: JunkScopes) -> bool {
        let on = |scope: JunkScope| scope.of(scopes) && scopes.schedule;
        let mut changed = false;
        for scope in JunkScope::ALL.iter().filter(|scope| !on(**scope)) {
            changed |= self.consent.processes.get_mut(*scope).disarm();
        }
        changed
    }
}
