use crate::features::access::SharingState;
use crate::features::accounts::Open;
use crate::features::approvals::ApprovalsState;
use crate::features::billing::BillingState;
use crate::features::log::LogState;
use crate::features::mini::MiniState;
use crate::features::moves::MoveState;
use crate::features::offline::OfflineState;
use crate::features::recover::RecoverState;
use crate::features::report::{Report, REPORT};
use crate::features::requests::RequestsState;
use crate::features::team::TeamState;
use crate::features::tour::TourState;
use crate::features::updates::UpdatesState;
use crate::platform::config::Config;
use crate::presentation::picture::Cropper;
use crate::Tray;
use passtuck_api::{Access, PreparedKey, Session, UnlockMethod};
use passtuck_core::billing::Promo;
use passtuck_core::security::totp::Totp;
use passtuck_core::vault::{Editor, Folder, Imported, Item, Secret, Trash, Vault};
use slint::Timer;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use zeroize::Zeroizing;

pub const FAVORITES: &str = "favorites";

pub const ALL: &str = "all";

pub const SEARCH: &str = "search";

pub struct ImportFile {
    pub name: String,
    pub bytes: Arc<Zeroizing<Vec<u8>>>,
    pub found: Option<Arc<Imported>>,
}

#[derive(Default)]
pub struct State {
    pub config: Config,
    pub session: Option<Arc<Session>>,
    pub others: Vec<Open>,
    pub epoch: u64,
    pub vault: Vault,
    pub items: HashMap<String, Vec<Item>>,
    pub loading: HashSet<String>,
    pub open: HashSet<String>,
    pub view: String,
    pub item: Option<String>,
    pub secret: Option<Secret>,
    pub shown: HashSet<String>,
    pub notes_shown: bool,
    pub totp: Option<Totp>,
    pub editor: Option<Editor>,
    pub prepared: Option<Arc<PreparedKey>>,
    pub without_key: bool,
    pub unlock: UnlockMethod,
    pub photo: Option<i64>,
    pub cropper: Option<Cropper>,
    pub photo_job: u32,
    pub telegram_link: Option<String>,
    pub draft_icon: Option<String>,
    pub import: Option<ImportFile>,
    pub import_job: u32,
    pub trash: Option<Trash>,
    pub trash_busy: bool,
    pub approvals: Option<ApprovalsState>,
    pub report: Option<Report>,
    pub team: Option<TeamState>,
    pub log: Option<LogState>,
    pub access: HashMap<String, Access>,
    pub sharing: Option<SharingState>,
    pub requests: Option<RequestsState>,
    pub billing: BillingState,
    pub promo: Option<Promo>,
    pub promo_copied: Timer,
    pub tour: TourState,
    pub moves: MoveState,
    pub recover: RecoverState,
    pub mini: MiniState,
    pub offline: OfflineState,
    pub updates: UpdatesState,
    pub tray: Option<Tray>,
    pub toast: Timer,
    pub clipboard: Timer,
    pub tick: Timer,
    pub idle: Timer,
    pub telegram: Timer,
    pub draft_wait: Timer,
    pub copied: Option<Zeroizing<String>>,
}

impl State {
    pub fn everywhere(&self) -> bool {
        [ALL, FAVORITES, SEARCH, REPORT].contains(&self.view.as_str())
    }

    pub fn collection(&self) -> bool {
        self.everywhere() || self.vault.groups.iter().any(|g| g.id == self.view)
    }

    pub fn wanted(&self) -> Vec<String> {
        let all = self.everywhere();
        self.vault
            .folders
            .iter()
            .filter(|f| all || f.id == self.view || f.group.as_ref() == Some(&self.view))
            .map(|f| f.id.clone())
            .collect()
    }

    pub fn waiting(&self) -> bool {
        self.wanted().iter().any(|f| self.loading.contains(f))
    }

    pub fn locate(&self, id: &str) -> Option<(&Folder, &Item)> {
        let folders = self.vault.folders.iter();
        folders.filter_map(|f| Some((f, self.items.get(&f.id)?.iter().find(|i| i.id == id)?))).next()
    }

    pub fn current(&self) -> Option<(&Folder, &Item)> {
        self.locate(self.item.as_deref()?)
    }

    pub fn forget_item(&mut self) {
        self.item = None;
        self.secret = None;
        self.shown.clear();
        self.notes_shown = false;
        self.totp = None;
        self.editor = None;
        self.draft_icon = None;
        self.draft_wait.stop();
        self.tick.stop();
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

pub fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}
