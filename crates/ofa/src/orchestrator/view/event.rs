//! What the orchestrator view asks its window to do: the events the window
//! handles from its tick (see `tab.rs`).

use gpui::EventEmitter;

/// What the view asks its host to do.
#[derive(Clone, Debug)]
pub(crate) enum Event {
    LoadAgents {
        endpoint: Option<String>,
    },
    /// Show the pane a run's agent is in, on the endpoint the host listed it
    /// from.
    OpenRun {
        endpoint: usize,
        pane_id: String,
    },
    /// Show a run's Herdr workspace on the host it is on: `None` for this
    /// machine, else an SSH destination.
    OpenWorkspace {
        host: Option<String>,
        session: Option<String>,
        workspace_id: String,
    },
    /// Open a web address, such as an issue's page, in a browser tab.
    OpenUrl(String),
    /// Sign in to GitHub, which the view needs to list a repository.
    SignIn,
    /// Move the view into a window of its own.
    OpenWindow,
    /// Start `request` on the host `endpoint`, which the window sets it up
    /// for, then hands back through [`OrchestratorView::dispatch_elsewhere`].
    Dispatch {
        request: Box<super::super::DispatchRequest>,
        endpoint: String,
    },
    /// Open a saved database connection's client in a new terminal tab,
    /// with `file` fed into it when given.
    OpenDatabase {
        connection: Box<crate::databases::Connection>,
        file: Option<std::path::PathBuf>,
    },
    /// Open a pod's logs, shell or description in a new terminal tab.
    OpenKube(Box<crate::kube::Launch>),
    /// Open an Argo CD application's details, diff or sync in a terminal tab.
    OpenArgo(Box<crate::argocd::Launch>),
    /// Open a file of the checkout in a code tab.
    OpenFile {
        path: std::path::PathBuf,
    },
    /// Open the checkout's review of its changes at one changed file,
    /// relative to the checkout.
    OpenReviewAt {
        path: String,
    },
    /// Open the fan-out dialog of the view's workspace with `prompt`, to fix
    /// a security alert. Nothing starts until the user confirms there.
    FixAlert {
        prompt: String,
    },
}

impl EventEmitter<Event> for super::OrchestratorView {}
