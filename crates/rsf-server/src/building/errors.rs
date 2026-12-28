//! `ConstructionErrors` phrases, `Construction.lastPlacementError`, and `BasePlayer.ShowToast`
//! (`gametip.showtoast_translated style token english overlay args…`).

use std::cell::RefCell;

use bevy_ecs::prelude::*;

/// `Translate.Phrase` (token, English).
pub type Phrase = (&'static str, &'static str);

pub const NO_PERMISSION: Phrase = (
    "error_buildpermission",
    "You don't have permission to build here",
);
pub const STACK_PRIVILEGE: Phrase = ("error_stackprivilege", "Cannot stack building privileges");
pub const CANNOT_ATTACH_TO_UNAUTHORIZED: Phrase = (
    "error_cannotattachtounauth",
    "Cannot attach to unauthorized building",
);
pub const CANNOT_CONNECT_TWO_BUILDINGS: Phrase = (
    "error_connecttwobuildings",
    "Cannot connect two buildings with cupboards",
);
pub const THROUGH_ROCK: Phrase = ("error_throughrock", "Placing through rock");
pub const THROUGH_WALLS: Phrase = ("error_throughwalls", "Placing through walls");
pub const INSIDE_OBJECTS: Phrase = ("error_insideobjects", "Can't deploy inside objects");
pub const TOO_CLOSE_TO_ROAD: Phrase = ("error_tooclosetoroad", "Placing too close to road");
pub const TOO_FAR_AWAY: Phrase = ("error_toofar", "Too far away");
pub const TOO_CLOSE_TO: Phrase = ("error_toocloseto", "Too close to {0}");
pub const NOT_ENOUGH_SPACE: Phrase = ("error_notenoughspace", "Not enough space");
pub const TOO_CLOSE_TO_MONUMENT: Phrase =
    ("error_tooclosetomonument", "Cannot build this close to {0}");
pub const BLOCKED_BY_TERRAIN: Phrase = ("error_blockedbyterrain", "Blocked by terrain");
pub const NOT_STABLE_ENOUGH: Phrase = ("error_notstableenough", "Not stable enough");
pub const MUST_PLACE_ON_CONSTRUCTION: Phrase = (
    "error_wantsconstruction",
    "Must be placed on a construction",
);
pub const CANT_PLACE_ON_CONSTRUCTION: Phrase = (
    "error_doesnotwantconstruction",
    "Cannot be placed on constructions",
);
pub const CANT_PLACE_ON_MONUMENT: Phrase =
    ("error_cantplaceonmonument", "Cannot be placed on monument");
pub const NOT_IN_TERRAIN: Phrase = ("error_notinterrain", "Not in terrain");
pub const INVALID_AREA_VEHICLE_LARGE: Phrase = (
    "error_invalidarea_vehiclelarge",
    "Cannot deploy near a large vehicle",
);
pub const INVALID_ANGLE: Phrase = ("error_invalidangle", "Invalid angle");
pub const INVALID_ENTITY: Phrase = ("error_invalidentitycheck", "Invalid entity");
pub const WANTS_WATER: Phrase = ("error_inwater_wants", "Must be placed in water");
pub const WANTS_WATER_BODY: Phrase = (
    "error_inwater_wants_body",
    "Must be placed in a body of water",
);
pub const IN_WATER: Phrase = ("error_inwater", "Can't be placed in water");
pub const COULDNT_FIND_CONSTRUCTION: Phrase = (
    "error_counlndfindconstruction",
    "Couldn't find construction",
);
pub const COULDNT_FIND_ENTITY: Phrase = ("error_counlndfindentity", "Couldn't find entity");
pub const COULDNT_FIND_SOCKET: Phrase = ("error_counlndfindsocket", "Couldn't find socket");
pub const ANTIHACK_WITH_REASON: Phrase = ("error_antihack_reason", "Anti hack! ({0})");
pub const CANT_DEPLOY_ON_DOOR: Phrase = ("error_cantdeployondoor", "Can't deploy on door");
pub const DEPLOYABLE_MISMATCH: Phrase = ("error_deployablemismatch", "Deployable mismatch!");
pub const LINE_OF_SIGHT_BLOCKED: Phrase = ("error_lineofsightblocked", "Line of sight blocked");
pub const PARENT_TOO_FAR: Phrase = ("error_parenttoofar", "Parent too far away");
pub const SOCKET_OCCUPIED: Phrase = ("error_sockectoccupied", "Target socket is occupied");
pub const SOCKET_NOT_FEMALE: Phrase = ("error_socketnotfemale", "Target socket is not female");
pub const WANTS_INSIDE: Phrase = ("error_wantsinside", "Must be placed inside your base");
pub const WANTS_OUTSIDE: Phrase = ("error_wantsoutside", "Can't be placed inside a base");
pub const MUST_PLACE_ON_NETTING: Phrase = (
    "error_placement_needs_netting",
    "Must be placed on boat building netting",
);
pub const CANT_PLACE_ON_NETTING: Phrase = (
    "error_placement_no_netting",
    "Can't be placed on boat building netting",
);
pub const MUST_PLACE_ON_BOAT: Phrase = ("error_wantsboat", "Must be placed on a player boat in edit mode");
pub const CANNOT_PLACE_ON_BOAT: Phrase = ("error_no_boat", "Cannot be placed on boats");
pub const REQUIRES_HULL: Phrase = ("error_requiresHull", "Must be placed on the boat hull");
pub const BOAT_ENTITY_LIMIT: Phrase = ("error_boatbuilding_entity_limit", "Cannot deploy any more of this item.");
pub const SKIN_NOT_OWNED: Phrase = ("error_skinnotowned", "Skin not owned");
pub const CANT_UPGRADE_RECENTLY_DAMAGED: Phrase = (
    "error_upgraderecentlydamaged",
    "Recently damaged, upgradable in {0} seconds",
);

/// `GameTip.Styles.Error`.
pub const STYLE_ERROR: i32 = 5;

/// `Construction.lastPlacementError` (a phrase, or a formatted "Too close to X") and
/// `lastPlacementErrorDebug`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LastError {
    pub phrase: Option<(String, String)>,
    pub debug: String,
}

/// The per-`DoBuild` error slot placement code writes into (the static fields of `Construction`).
#[derive(Debug, Default)]
pub struct ErrorSlot(pub RefCell<LastError>);

impl ErrorSlot {
    pub fn set(&self, p: Phrase) {
        self.0.borrow_mut().phrase = Some((p.0.to_owned(), p.1.to_owned()));
    }

    /// A phrase from data (`SocketMod.FailedPhrase`) or a formatted one.
    pub fn set_owned(&self, token: String, english: String) {
        self.0.borrow_mut().phrase = Some((token, english));
    }

    pub fn debug(&self, s: impl Into<String>) {
        self.0.borrow_mut().debug = s.into();
    }

    pub fn take(&self) -> LastError {
        std::mem::take(&mut *self.0.borrow_mut())
    }
}

/// port: BasePlayer.ShowToast — `SendConsoleCommand("gametip.showtoast_translated", (int)style,
/// phrase.token, phrase.english, overlay, arguments)`.
#[crate::probe::hit]
pub fn show_toast(world: &mut World, player: Entity, phrase: (&str, &str), args: &[String]) {
    show_toast_overlay(world, player, phrase, false, args);
}

/// [`show_toast`] with vanilla's `overlay` argument.
pub fn show_toast_overlay(world: &mut World, player: Entity, phrase: (&str, &str), overlay: bool, args: &[String]) {
    let mut a = vec![
        STYLE_ERROR.to_string(),
        phrase.0.to_owned(),
        phrase.1.to_owned(),
        if overlay { "True" } else { "False" }.to_owned(),
    ];
    a.extend(args.iter().cloned());
    crate::entity::rpc::send_console_command(world, player, "gametip.showtoast_translated", &a);
}
