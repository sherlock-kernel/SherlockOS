//! `sherlock_dialog_owner_v1` (lot Q-316): the portal backend claims the windows of the program
//! that draws an application's dialog (Evidence's file picker) for that application, when the
//! dialog cannot name its parent over Wayland: an X11 parent (`x11:<xid>`), or none at all.
//! `crate::foreign` gives each such window its owner; this module only keeps the claims, for
//! as long as the backend's object lives. Offered to the clients of the shell socket only.

use shell_protocol::server::sherlock_dialog_owner_v1::{self, SherlockDialogOwnerV1};
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, backend::ClientId,
};

use crate::State;

const VERSION: u32 = 1;

pub(super) fn create_global(dh: &DisplayHandle) {
    dh.create_global::<State, SherlockDialogOwnerV1, ()>(VERSION, ());
}

/// What the backend said of a process whose windows are dialogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Claim {
    /// The process whose windows are given.
    pub pid: u32,
    /// The portal's `parent_window`: `wayland:<handle>`, `x11:<xid>`, or empty.
    pub parent: String,
    /// The process of the application that asked, 0 when unknown.
    pub caller: u32,
    /// The portal's app id of the caller, empty for most programs of the host.
    pub app_id: String,
    pub modal: bool,
    /// The windows of the process already there: they are not given.
    pub before: Vec<u32>,
    /// The window that was active when the claim came: the last resort.
    pub active: Option<u32>,
}

/// The claims, with the object that made each.
#[derive(Default)]
pub(crate) struct Claims(Vec<(SherlockDialogOwnerV1, Claim)>);

impl Claims {
    /// The claim of process `pid`, the latest one.
    pub(crate) fn of(&self, pid: u32) -> Option<&Claim> {
        self.0
            .iter()
            .rev()
            .find(|(_, c)| c.pid == pid)
            .map(|c| &c.1)
    }

    fn forget(&mut self, resource: &SherlockDialogOwnerV1) {
        self.0.retain(|(r, _)| r != resource);
    }
}

impl State {
    /// Claims the next windows of `claim.pid` (what the request does, for the tests that have
    /// no shell client): kept until `resource` goes.
    pub(crate) fn add_claim(&mut self, resource: SherlockDialogOwnerV1, mut claim: Claim) {
        claim.before = self
            .space
            .elements()
            .filter(|w| self.client_pid(w) == claim.pid)
            .map(super::window_id)
            .collect();
        claim.active = self.focused_window().map(|w| super::window_id(&w));
        tracing::info!(
            pid = claim.pid,
            parent = claim.parent,
            caller = claim.caller,
            app_id = claim.app_id,
            "a program's windows claimed as dialogs"
        );
        self.shell.claims.0.retain(|(_, c)| c.pid != claim.pid);
        self.shell.claims.0.push((resource, claim));
    }

    /// The claims kept.
    pub(crate) fn claims(&self) -> &Claims {
        &self.shell.claims
    }
}

impl GlobalDispatch<SherlockDialogOwnerV1, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<SherlockDialogOwnerV1>,
        _: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        data_init.init(resource, ());
    }

    fn can_view(client: Client, _: &()) -> bool {
        super::is_shell_client(&client)
    }
}

impl Dispatch<SherlockDialogOwnerV1, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        resource: &SherlockDialogOwnerV1,
        request: sherlock_dialog_owner_v1::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use sherlock_dialog_owner_v1::Request;
        match request {
            Request::Claim {
                pid,
                parent,
                caller,
                app_id,
                modal,
            } => state.add_claim(
                resource.clone(),
                Claim {
                    pid,
                    parent,
                    caller,
                    app_id,
                    modal: modal != 0,
                    before: Vec::new(),
                    active: None,
                },
            ),
            Request::Destroy => state.shell.claims.forget(resource),
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, resource: &SherlockDialogOwnerV1, _: &()) {
        state.shell.claims.forget(resource);
    }
}
