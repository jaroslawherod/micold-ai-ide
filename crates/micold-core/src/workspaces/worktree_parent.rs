//! Worktree ids and parent links (spec 1857): the pure rules over one project's two maps, so the
//! daemon's catalog only decides *when* to apply them and what is live.
//!
//! A link stores ids, never names. A worktree that is deleted is *retired*: its id and its own link
//! go, and every link that pointed at it is marked removed (a tombstone). A later worktree with the
//! same directory name gets a fresh id, so it adopts nothing (FR-007).

use crate::workspaces::depth::{Depth, DepthRefusal, MaxDepth, RefusalTarget, Role, Standing};
use crate::workspaces::worktree::{ParentLink, ParentRef, ParentState, WorktreeId};
use std::collections::{BTreeMap, BTreeSet};

/// `dir_name` to id, one project.
pub type Ids = BTreeMap<String, WorktreeId>;
/// Child id to its link, one project.
pub type Links = BTreeMap<WorktreeId, ParentLink>;
/// Id to the stored role and depth of a worktree created with no link, one project (spec 2414 D3).
pub type Roles = BTreeMap<WorktreeId, Standing>;

/// The name `default` has as a parent, in ref form.
const DEFAULT_NAME: &str = crate::platform::mcp::tools::WorktreeRef::DEFAULT;

/// A parent as the creator names it: the project root, or a worktree by directory name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParentChoice {
    Default,
    Worktree(String),
}

/// A link resolved for display: the parent's current name (its last one when removed) and state.
/// `root` is a link to the project root, so a live worktree directory named `default` is told
/// apart from it by the link, never by the name (spec 1945).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentView {
    pub name: String,
    pub state: ParentState,
    pub root: bool,
    /// The parent's depth (spec 2286): 0 for the root, the live parent's depth, or the child's
    /// stored depth − 1 for a removed parent (1 when nothing is stored).
    pub parent_depth: u8,
}

impl ParentView {
    /// The label the sidebar shows (FR-010): `display` names a live or removed parent by its
    /// directory name, and answers the parent's display name (a rename override), or itself.
    pub fn label(
        &self,
        display: impl Fn(&str) -> String,
    ) -> crate::workspaces::worktree::ParentLabel {
        crate::workspaces::worktree::ParentLabel {
            name: if self.root {
                self.name.clone()
            } else {
                display(&self.name)
            },
            removed: self.state == ParentState::Removed,
        }
    }

    /// The parent's directory while it is a live worktree (#2174, FR-022): `None` for the project
    /// root and for a removed or no longer known parent, which the client nests under the root.
    pub fn live_dir(&self) -> Option<&str> {
        (!self.root && self.state == ParentState::Known).then_some(self.name.as_str())
    }

    /// What a `WorktreeSnapshot` carries of this parent: its [label](Self::label) and its
    /// [live directory](Self::live_dir).
    pub fn wire(
        &self,
        display: impl Fn(&str) -> String,
    ) -> (crate::workspaces::worktree::ParentLabel, Option<String>) {
        (self.label(display), self.live_dir().map(str::to_owned))
    }
}

/// The depth of the worktree `child` (spec 2286 D1): its stored depth, else derived from its link:
/// no link is 1, parent `default` 1, a live parent's depth + 1, a removed parent 2. Bounded by the
/// number of links and saturating, so it never loops.
fn depth_by_id(ids: &Ids, links: &Links, child: WorktreeId) -> u8 {
    let mut above = 0u8;
    let mut current = child;
    for _ in 0..=links.len() {
        let Some(link) = links.get(&current) else {
            return above.saturating_add(1);
        };
        if let Some(depth) = link.depth {
            return above.saturating_add(depth);
        }
        match link.parent {
            ParentRef::Default => return above.saturating_add(1),
            ParentRef::Worktree(parent)
                if !link.removed && ids.values().any(|id| *id == parent) =>
            {
                above = above.saturating_add(1);
                current = parent;
            }
            ParentRef::Worktree(_) => return above.saturating_add(2),
        }
    }
    above.saturating_add(1)
}

/// Store the derived depth on every link lacking one, and the migration role (`worker`) on every
/// link lacking that (spec 2414 FR-007). Returns whether any link changed.
fn backfill(ids: &Ids, links: &mut Links) -> bool {
    let missing: Vec<(WorktreeId, u8)> = links
        .iter()
        .filter(|(_, link)| link.depth.is_none() || link.role.is_none())
        .map(|(child, _)| (*child, depth_by_id(ids, links, *child)))
        .collect();
    for (child, depth) in &missing {
        if let Some(link) = links.get_mut(child) {
            link.depth = Some(*depth);
            link.role.get_or_insert(Role::Worker);
        }
    }
    !missing.is_empty()
}

fn retire(ids: &mut Ids, links: &mut Links, roles: &mut Roles, dir: &str) {
    if !ids.contains_key(dir) {
        return;
    }
    // Before the chain loses `dir`, so its descendants keep the depth they have now.
    backfill(ids, links);
    let Some(id) = ids.remove(dir) else { return };
    links.remove(&id);
    roles.remove(&id);
    for link in links.values_mut() {
        if link.parent == ParentRef::Worktree(id) {
            link.removed = true;
        }
    }
}

/// Bring the maps in line with `live`, the directory names the caller holds to exist: mint an id
/// for each live worktree without one, retire the ids of worktrees no longer live, keep each live
/// parent's `last_name` current. Returns whether anything changed.
pub fn reconcile(
    ids: &mut Ids,
    links: &mut Links,
    roles: &mut Roles,
    live: &BTreeSet<String>,
) -> bool {
    let mut changed = false;
    for dir in live {
        if !ids.contains_key(dir) {
            ids.insert(dir.clone(), WorktreeId::mint());
            changed = true;
        }
    }
    let dead: Vec<String> = ids.keys().filter(|d| !live.contains(*d)).cloned().collect();
    changed |= !dead.is_empty();
    for dir in dead {
        retire(ids, links, roles, &dir);
    }
    let names: BTreeMap<WorktreeId, &String> = ids.iter().map(|(d, id)| (*id, d)).collect();
    let before = (links.len(), roles.len());
    links.retain(|child, _| names.contains_key(child));
    roles.retain(|id, _| names.contains_key(id));
    changed |= (links.len(), roles.len()) != before;
    for link in links.values_mut() {
        let ParentRef::Worktree(parent) = link.parent else {
            continue;
        };
        match names.get(&parent) {
            Some(name) if !link.removed && link.last_name != **name => {
                link.last_name = (*name).clone();
                changed = true;
            }
            None if !link.removed => {
                link.removed = true;
                changed = true;
            }
            _ => {}
        }
    }
    changed |= backfill(ids, links);
    changed
}

/// Where a new worktree goes and the depth the limit admitted it at. Built only by [`place`], so
/// what is recorded was checked; [`record`] stores the depth the parent gives it by then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    parent: ParentChoice,
    standing: Standing,
}

impl Placement {
    pub fn parent(&self) -> &ParentChoice {
        &self.parent
    }

    pub fn depth(&self) -> Depth {
        self.standing.depth()
    }
}

/// The depth of `dir` (`None` is the project root) among the linked worktrees' `views`.
pub fn depth_of(views: &BTreeMap<String, ParentView>, dir: Option<&str>) -> Depth {
    match dir {
        None => Depth(0),
        Some(dir) => Depth(
            views
                .get(dir)
                .map_or(1, |v| v.parent_depth.saturating_add(1)),
        ),
    }
}

/// Admit a new worktree under `choice` when its depth is at most `max` (spec 2286 FR-004).
/// `None` (the caller's own worktree is unknown) is depth 1 and never refused. A refusal names no
/// worktree yet: [`DepthRefusal::naming`] adds the directory when the caller knows it.
pub fn place(
    choice: Option<ParentChoice>,
    views: &BTreeMap<String, ParentView>,
    max: MaxDepth,
) -> Result<Option<Placement>, DepthRefusal> {
    let Some(parent) = choice else {
        return Ok(None);
    };
    let parent_depth = match &parent {
        ParentChoice::Default => Depth(0),
        ParentChoice::Worktree(dir) => depth_of(views, Some(dir)),
    };
    let depth = Depth(parent_depth.0.saturating_add(1));
    if depth.0 > max.get() {
        return Err(DepthRefusal {
            attempted: depth,
            max,
            target: RefusalTarget::NewWorktree(None),
        });
    }
    Ok(Some(Placement {
        parent,
        standing: Standing::worker(depth),
    }))
}

/// Record a newly created worktree `dir`: always a fresh id (retiring a stale one of the same
/// name), and a link when `parent` is given. A parent without an id yet is minted one. Returns the
/// depth stored: one below the parent as it is now, which an adoption may have moved since the
/// placement (FR-018), so the caller checks it against the limit again.
pub fn record(
    ids: &mut Ids,
    links: &mut Links,
    roles: &mut Roles,
    dir: &str,
    placement: Option<&Placement>,
) -> Depth {
    retire(ids, links, roles, dir);
    let child = WorktreeId::mint();
    ids.insert(dir.to_string(), child);
    let Some(placement) = placement else {
        return unlinked(roles, child);
    };
    let (parent, last_name, depth) = match placement.parent() {
        ParentChoice::Default => (ParentRef::Default, DEFAULT_NAME, placement.depth()),
        ParentChoice::Worktree(name) if name == dir => return unlinked(roles, child),
        ParentChoice::Worktree(name) => match ids.get(name).copied() {
            Some(id) => {
                let depth = Depth(depth_by_id(ids, links, id).saturating_add(1));
                (ParentRef::Worktree(id), name.as_str(), depth)
            }
            None => {
                let id = WorktreeId::mint();
                ids.insert(name.clone(), id);
                (ParentRef::Worktree(id), name.as_str(), placement.depth())
            }
        },
    };
    links.insert(
        child,
        ParentLink {
            parent,
            removed: false,
            last_name: last_name.to_owned(),
            depth: Some(depth.0),
            role: Some(placement.standing.role()),
        },
    );
    depth
}

/// A worktree with no link (the user's, or one an agent made with no known parent) keeps its role
/// and depth in `roles`: a worker at depth 1. A link to `default` is not an option, it would make
/// the worktree `recorded` rather than the implicit child it is (spec 2414 D3).
fn unlinked(roles: &mut Roles, child: WorktreeId) -> Depth {
    let depth = Depth(1);
    roles.insert(child, Standing::worker(depth));
    depth
}

/// The worktree and the parent an adoption is about, by identity: a name deleted and recreated is
/// another worktree (FR-007, FR-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdoptionIds {
    pub worktree: WorktreeId,
    pub parent: ParentRef,
}

/// Why an adoption is refused (FR-018). Nothing is changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdoptRefusal {
    UnknownWorktree,
    /// It has a live parent, of this name.
    HasParent(String),
    UnknownParent,
    /// The parent named is the worktree itself.
    Itself,
    /// The parent named is below the worktree.
    Below,
    TooDeep(DepthRefusal),
    /// The worktree or the parent is not the one the user was asked about.
    Changed,
}

/// The parent of `child` while it is live.
fn live_parent(ids: &Ids, links: &Links, child: WorktreeId) -> Option<ParentRef> {
    let link = links.get(&child).filter(|link| !link.removed)?;
    match link.parent {
        ParentRef::Worktree(parent) if !ids.values().any(|id| *id == parent) => None,
        parent => Some(parent),
    }
}

/// How many live links lead from `from` up to `top`: 0 for `top` itself, `None` when it is not
/// below it. Bounded by the number of links, so it never loops.
fn steps_below(ids: &Ids, links: &Links, from: WorktreeId, top: WorktreeId) -> Option<u8> {
    let mut current = from;
    for steps in 0..=links.len() {
        if current == top {
            return Some(u8::try_from(steps).unwrap_or(u8::MAX));
        }
        match live_parent(ids, links, current) {
            Some(ParentRef::Worktree(parent)) => current = parent,
            _ => return None,
        }
    }
    None
}

/// An adoption that passed its checks: the identities, and the depth each moved worktree gets (the
/// adopted one and every live one below it), by directory name.
struct Adoption {
    ids: AdoptionIds,
    last_name: String,
    moved: BTreeMap<String, Depth>,
}

fn plan_adoption(
    ids: &Ids,
    links: &Links,
    dir: &str,
    choice: &ParentChoice,
    max: MaxDepth,
) -> Result<Adoption, AdoptRefusal> {
    let child = *ids.get(dir).ok_or(AdoptRefusal::UnknownWorktree)?;
    if live_parent(ids, links, child).is_some() {
        let name = views(ids, links).remove(dir).map(|view| view.name);
        return Err(AdoptRefusal::HasParent(name.unwrap_or_default()));
    }
    let (parent, last_name, above) = match choice {
        ParentChoice::Default => (ParentRef::Default, DEFAULT_NAME, 0),
        ParentChoice::Worktree(name) => {
            let id = *ids.get(name).ok_or(AdoptRefusal::UnknownParent)?;
            match steps_below(ids, links, id, child) {
                Some(0) => return Err(AdoptRefusal::Itself),
                Some(_) => return Err(AdoptRefusal::Below),
                None => {}
            }
            let above = depth_by_id(ids, links, id);
            (ParentRef::Worktree(id), name.as_str(), above)
        }
    };
    let moved: BTreeMap<String, Depth> = ids
        .iter()
        .filter_map(|(name, id)| {
            let steps = steps_below(ids, links, *id, child)?;
            let depth = above.saturating_add(1).saturating_add(steps);
            Some((name.clone(), Depth(depth)))
        })
        .collect();
    if let Some((name, depth)) = moved.iter().max_by_key(|(_, depth)| depth.0) {
        if depth.0 > max.get() {
            return Err(AdoptRefusal::TooDeep(DepthRefusal {
                attempted: *depth,
                max,
                target: RefusalTarget::Adopted(name.clone()),
            }));
        }
    }
    Ok(Adoption {
        ids: AdoptionIds {
            worktree: child,
            parent,
        },
        last_name: last_name.to_owned(),
        moved,
    })
}

/// Whether `dir` may be adopted under `choice` now, and the identities the user is asked about.
pub fn check_adoption(
    ids: &Ids,
    links: &Links,
    dir: &str,
    choice: &ParentChoice,
    max: MaxDepth,
) -> Result<AdoptionIds, AdoptRefusal> {
    plan_adoption(ids, links, dir, choice, max).map(|adoption| adoption.ids)
}

/// Give the worktree `dir`, which has no live parent, the parent the user allowed (FR-018):
/// `asked` is what the prompt was about. It keeps its id, so its own children stay its children,
/// and its role; it and every live worktree below it get the depth of their new place, returned by
/// directory name.
pub fn adopt(
    ids: &Ids,
    links: &mut Links,
    roles: &mut Roles,
    dir: &str,
    asked: AdoptionIds,
    choice: &ParentChoice,
    max: MaxDepth,
) -> Result<BTreeMap<String, Depth>, AdoptRefusal> {
    let adoption = plan_adoption(ids, links, dir, choice, max)?;
    if adoption.ids != asked {
        return Err(AdoptRefusal::Changed);
    }
    let child = asked.worktree;
    let role = standing_of(ids, links, roles, dir).role();
    backfill(ids, links);
    roles.remove(&child);
    links.insert(
        child,
        ParentLink {
            parent: asked.parent,
            removed: false,
            last_name: adoption.last_name,
            depth: None,
            role: Some(role),
        },
    );
    for (name, depth) in &adoption.moved {
        if let Some(link) = ids.get(name).and_then(|id| links.get_mut(id)) {
            link.depth = Some(depth.0);
        }
    }
    Ok(adoption.moved)
}

/// The worktree `dir` was deleted: its children become removed, its own entries go.
pub fn forget(ids: &mut Ids, links: &mut Links, roles: &mut Roles, dir: &str) {
    retire(ids, links, roles, dir);
}

/// Each linked worktree's parent, by the child's directory name.
pub fn views(ids: &Ids, links: &Links) -> BTreeMap<String, ParentView> {
    let parent_depth = |id: &WorktreeId| depth_by_id(ids, links, *id).saturating_sub(1);
    let names: BTreeMap<WorktreeId, &String> = ids.iter().map(|(d, id)| (*id, d)).collect();
    ids.iter()
        .filter_map(|(dir, id)| {
            let link = links.get(id)?;
            let view = match link.parent {
                ParentRef::Default => ParentView {
                    name: DEFAULT_NAME.into(),
                    state: ParentState::Known,
                    root: true,
                    parent_depth: parent_depth(id),
                },
                ParentRef::Worktree(parent) => match names.get(&parent) {
                    Some(name) if !link.removed => ParentView {
                        name: (*name).clone(),
                        state: ParentState::Known,
                        root: false,
                        parent_depth: parent_depth(id),
                    },
                    _ => ParentView {
                        name: link.last_name.clone(),
                        state: ParentState::Removed,
                        root: false,
                        parent_depth: parent_depth(id),
                    },
                },
            };
            Some((dir.clone(), view))
        })
        .collect()
}

/// The stored role and depth of the worktree `dir` (spec 2414 FR-007): its link's, else its
/// `roles` entry, else `worker` at the derived depth (a worktree from before the feature).
pub fn standing_of(ids: &Ids, links: &Links, roles: &Roles, dir: &str) -> Standing {
    let Some(id) = ids.get(dir) else {
        return Standing::worker(Depth(1));
    };
    match links.get(id) {
        Some(link) => Standing::stored(
            link.role.unwrap_or(Role::Worker),
            Depth(depth_by_id(ids, links, *id)),
        ),
        None => roles
            .get(id)
            .copied()
            .unwrap_or_else(|| Standing::worker(Depth(depth_by_id(ids, links, *id)))),
    }
}

/// [`standing_of`] for every worktree with an id, by directory name.
pub fn standings(ids: &Ids, links: &Links, roles: &Roles) -> BTreeMap<String, Standing> {
    ids.keys()
        .map(|dir| (dir.clone(), standing_of(ids, links, roles, dir)))
        .collect()
}

/// A caller's parent, as it sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParentSide {
    /// A live parent; `recorded == false` is the implicit `default` of an unparented worktree.
    /// `root` is the project root, else a worktree named `name` (which may be `"default"`).
    Known {
        name: String,
        recorded: bool,
        root: bool,
    },
    /// The parent was removed: no sessions, no siblings.
    Removed { last_name: String },
}

/// A direct child; `implicit` only for an unparented child of `default`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Child {
    pub name: String,
    pub implicit: bool,
}

/// Where a worktree stands (spec 1945): its parent, siblings and direct children, by directory
/// name (`default` is `"default"`), sorted by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Neighbourhood {
    pub parent: Option<ParentSide>,
    pub siblings: Vec<String>,
    pub children: Vec<Child>,
}

/// The neighbourhood of `own` (`None` is `default`) among the `live` worktrees, whose recorded
/// links are `views`. A worktree with no recorded link is an implicit child of `default`, for
/// visibility only. An `own` that is not live has an empty neighbourhood.
pub fn neighbourhood(
    live: &BTreeSet<String>,
    views: &BTreeMap<String, ParentView>,
    own: Option<&str>,
) -> Neighbourhood {
    // The live parent of `dir` (`None` is the project root) and whether it was recorded: the
    // recorded one, else the root. `None` when it was removed.
    let parent_of = |dir: &str| match views.get(dir) {
        None => Some((None, false)),
        Some(v) if v.state == ParentState::Known => {
            Some(((!v.root).then_some(v.name.as_str()), true))
        }
        Some(_) => None,
    };
    // A live directory named `default` is not the project root: it has no parent and no siblings,
    // and is nobody's child; a worktree recorded under it is its child.
    let children_of = |parent: Option<&str>| {
        live.iter()
            .filter(|d| d.as_str() != DEFAULT_NAME)
            .filter(|d| parent_of(d).is_some_and(|(p, _)| p == parent))
            .map(|d| Child {
                name: d.clone(),
                implicit: parent.is_none() && parent_of(d).is_some_and(|(_, rec)| !rec),
            })
            .collect()
    };
    let Some(own) = own else {
        return Neighbourhood {
            parent: None,
            siblings: Vec::new(),
            children: children_of(None),
        };
    };
    if !live.contains(own) {
        return Neighbourhood::default();
    }
    if own == DEFAULT_NAME {
        return Neighbourhood {
            children: children_of(Some(own)),
            ..Neighbourhood::default()
        };
    }
    let (parent, siblings) = match parent_of(own) {
        Some((dir, recorded)) => (
            ParentSide::Known {
                name: dir.unwrap_or(DEFAULT_NAME).to_string(),
                recorded,
                root: dir.is_none(),
            },
            live.iter()
                .filter(|d| {
                    d.as_str() != own
                        && d.as_str() != DEFAULT_NAME
                        && parent_of(d).is_some_and(|(p, _)| p == dir)
                })
                .cloned()
                .collect(),
        ),
        None => (
            ParentSide::Removed {
                last_name: views[own].name.clone(),
            },
            Vec::new(),
        ),
    };
    Neighbourhood {
        parent: Some(parent),
        siblings,
        children: children_of(Some(own)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspaces::depth::Role;

    /// Record `dir` under `choice` as an agent tool does: placed under the hard maximum first.
    fn record_under(
        ids: &mut Ids,
        links: &mut Links,
        roles: &mut Roles,
        dir: &str,
        choice: ParentChoice,
    ) {
        let max = MaxDepth::try_from(i64::from(MaxDepth::HARD_MAX)).unwrap();
        let placement = place(Some(choice), &views(ids, links), max).expect("within the limit");
        record(ids, links, roles, dir, placement.as_ref());
    }

    fn live(dirs: &[&str]) -> BTreeSet<String> {
        dirs.iter().map(|d| d.to_string()).collect()
    }

    fn name_of(views: &BTreeMap<String, ParentView>, dir: &str) -> (String, ParentState) {
        let v = &views[dir];
        (v.name.clone(), v.state)
    }

    #[test]
    fn reconcile_mints_once_and_keeps_ids() {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        assert!(reconcile(
            &mut ids,
            &mut links,
            &mut roles,
            &live(&["a", "b"])
        ));
        let first = ids.clone();
        assert_eq!(first.len(), 2);
        assert!(!reconcile(
            &mut ids,
            &mut links,
            &mut roles,
            &live(&["a", "b"])
        ));
        assert_eq!(ids, first);
    }

    #[test]
    fn a_vanished_parent_tombstones_its_children_and_a_same_name_worktree_adopts_none() {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        reconcile(&mut ids, &mut links, &mut roles, &live(&["w"]));
        record_under(
            &mut ids,
            &mut links,
            &mut roles,
            "c",
            ParentChoice::Worktree("w".into()),
        );
        assert_eq!(name_of(&views(&ids, &links), "c").1, ParentState::Known);

        assert!(reconcile(&mut ids, &mut links, &mut roles, &live(&["c"])));
        assert_eq!(
            name_of(&views(&ids, &links), "c"),
            ("w".to_string(), ParentState::Removed)
        );
        reconcile(&mut ids, &mut links, &mut roles, &live(&["c", "w"]));
        assert_eq!(
            name_of(&views(&ids, &links), "c"),
            ("w".to_string(), ParentState::Removed),
            "a new worktree named like the old parent is not its parent"
        );
    }

    #[test]
    fn default_links_are_never_removed() {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        record_under(&mut ids, &mut links, &mut roles, "c", ParentChoice::Default);
        reconcile(&mut ids, &mut links, &mut roles, &live(&["c", "x"]));
        reconcile(&mut ids, &mut links, &mut roles, &live(&["c"]));
        assert_eq!(
            name_of(&views(&ids, &links), "c"),
            ("default".to_string(), ParentState::Known)
        );
    }

    #[test]
    fn forgetting_a_child_drops_its_entries_and_a_parent_tombstones() {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        reconcile(&mut ids, &mut links, &mut roles, &live(&["w"]));
        record_under(
            &mut ids,
            &mut links,
            &mut roles,
            "c",
            ParentChoice::Worktree("w".into()),
        );
        forget(&mut ids, &mut links, &mut roles, "c");
        assert!(!ids.contains_key("c") && links.is_empty());
        record_under(
            &mut ids,
            &mut links,
            &mut roles,
            "d",
            ParentChoice::Worktree("w".into()),
        );
        forget(&mut ids, &mut links, &mut roles, "w");
        assert_eq!(name_of(&views(&ids, &links), "d").1, ParentState::Removed);
        let child = ids["d"];
        assert!(
            links[&child].removed,
            "the persisted link is flagged, not only reported through the missing id"
        );
    }

    #[test]
    fn recording_over_a_stale_id_replaces_it_and_tombstones_its_children() {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        reconcile(&mut ids, &mut links, &mut roles, &live(&["w"]));
        record_under(
            &mut ids,
            &mut links,
            &mut roles,
            "c",
            ParentChoice::Worktree("w".into()),
        );
        let stale = ids["w"];
        record(&mut ids, &mut links, &mut roles, "w", None);
        assert_ne!(ids["w"], stale);
        assert_eq!(name_of(&views(&ids, &links), "c").1, ParentState::Removed);
    }

    fn view(name: &str, state: ParentState) -> ParentView {
        ParentView {
            name: name.into(),
            state,
            root: false,
            parent_depth: 0,
        }
    }

    /// A link to the project root.
    fn root() -> ParentView {
        ParentView {
            root: true,
            ..known("default")
        }
    }

    fn known(name: &str) -> ParentView {
        view(name, ParentState::Known)
    }

    fn views_of(pairs: &[(&str, ParentView)]) -> BTreeMap<String, ParentView> {
        pairs
            .iter()
            .map(|(d, v)| (d.to_string(), v.clone()))
            .collect()
    }

    fn child(name: &str, implicit: bool) -> Child {
        Child {
            name: name.into(),
            implicit,
        }
    }

    #[test]
    fn an_unparented_worktree_has_the_implicit_default_parent_and_unparented_siblings() {
        let n = neighbourhood(
            &live(&["a", "b", "c"]),
            &views_of(&[("c", known("a"))]),
            Some("a"),
        );
        assert_eq!(
            n.parent,
            Some(ParentSide::Known {
                name: "default".into(),
                recorded: false,
                root: true
            })
        );
        assert_eq!(n.siblings, ["b"]);
        assert_eq!(n.children, [child("c", false)]);
    }

    #[test]
    fn siblings_are_mutual_between_a_recorded_and_an_implicit_default_parent() {
        let v = views_of(&[("d", root())]);
        let l = live(&["a", "b", "d"]);
        let from_d = neighbourhood(&l, &v, Some("d"));
        assert_eq!(
            from_d.parent,
            Some(ParentSide::Known {
                name: "default".into(),
                recorded: true,
                root: true
            })
        );
        assert_eq!(from_d.siblings, ["a", "b"]);
        assert!(from_d.children.is_empty());
        assert_eq!(neighbourhood(&l, &v, Some("a")).siblings, ["b", "d"]);
    }

    #[test]
    fn a_removed_parent_leaves_no_siblings() {
        let v = views_of(&[
            ("c", view("gone", ParentState::Removed)),
            ("e", view("gone", ParentState::Removed)),
        ]);
        let n = neighbourhood(&live(&["c", "e"]), &v, Some("c"));
        assert_eq!(
            n.parent,
            Some(ParentSide::Removed {
                last_name: "gone".into()
            })
        );
        assert!(n.siblings.is_empty() && n.children.is_empty());
    }

    #[test]
    fn default_has_recorded_and_implicit_children_but_not_grandchildren_or_removed_ones() {
        let v = views_of(&[
            ("d", root()),
            ("c", known("a")),
            ("r", view("gone", ParentState::Removed)),
        ]);
        let n = neighbourhood(&live(&["a", "c", "d", "r"]), &v, None);
        assert_eq!(n.parent, None);
        assert!(n.siblings.is_empty());
        assert_eq!(n.children, [child("a", true), child("d", false)]);
    }

    #[test]
    fn a_worktree_that_is_not_live_has_an_empty_neighbourhood() {
        let n = neighbourhood(&live(&["a"]), &BTreeMap::new(), Some("ghost"));
        assert_eq!(n, Neighbourhood::default());
    }

    #[test]
    fn a_live_directory_named_default_is_not_the_project_root() {
        let l = live(&["a", "default"]);
        let own = neighbourhood(&l, &BTreeMap::new(), Some("default"));
        assert_eq!(own, Neighbourhood::default());
        let a = neighbourhood(&l, &BTreeMap::new(), Some("a"));
        assert!(a.siblings.is_empty(), "{a:?}");
        let root = neighbourhood(&l, &BTreeMap::new(), None);
        assert_eq!(root.children, [child("a", true)]);
    }

    #[test]
    fn a_worktree_recorded_under_a_directory_named_default_is_its_child_not_the_roots() {
        let l = live(&["a", "default", "k"]);
        let v = views_of(&[("k", known("default"))]);
        let k = neighbourhood(&l, &v, Some("k"));
        assert_eq!(
            k.parent,
            Some(ParentSide::Known {
                name: "default".into(),
                recorded: true,
                root: false
            })
        );
        assert!(
            k.siblings.is_empty(),
            "the root's children are not siblings: {k:?}"
        );
        let dir = neighbourhood(&l, &v, Some("default"));
        assert_eq!(dir.parent, None);
        assert_eq!(dir.children, [child("k", false)]);
        let root = neighbourhood(&l, &v, None);
        assert_eq!(root.children, [child("a", true)]);
        assert!(neighbourhood(&l, &v, Some("a")).siblings.is_empty());
    }

    /// #2174 T035 (FR-022): only a live worktree parent has a directory the wire may carry; the
    /// root, a removed parent and one whose id names no worktree any more have none.
    #[test]
    fn worktree_parent_live_dir_is_only_a_known_worktree() {
        assert_eq!(known("feature-auth").live_dir(), Some("feature-auth"));
        assert_eq!(root().live_dir(), None);
        assert_eq!(view("gone", ParentState::Removed).live_dir(), None);

        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        record_under(
            &mut ids,
            &mut links,
            &mut roles,
            "c",
            ParentChoice::Worktree("p".into()),
        );
        ids.remove("p");
        let unknown = &views(&ids, &links)["c"];
        assert_eq!(unknown.live_dir(), None, "{unknown:?}");
    }

    /// #2174 T035: `wire` is today's label and the live directory, from one view.
    #[test]
    fn worktree_parent_wire_is_the_label_and_the_live_dir() {
        let display = |dir: &str| format!("<{dir}>");
        for v in [
            known("feature-auth"),
            root(),
            view("gone", ParentState::Removed),
        ] {
            assert_eq!(
                v.wire(display),
                (v.label(display), v.live_dir().map(str::to_owned)),
                "{v:?}"
            );
        }
        let (label, dir) = known("feature-auth").wire(display);
        assert_eq!(
            (label.name.as_str(), dir.as_deref()),
            ("<feature-auth>", Some("feature-auth"))
        );
    }

    // Spec 2286 M1: depth along the parent chain.

    fn max(n: i64) -> MaxDepth {
        MaxDepth::try_from(n).unwrap()
    }

    fn worktree(name: &str) -> ParentChoice {
        ParentChoice::Worktree(name.into())
    }

    /// `default` → a → b → c, each recorded by an agent tool.
    fn chain() -> (Ids, Links, Roles) {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        record_under(&mut ids, &mut links, &mut roles, "a", ParentChoice::Default);
        record_under(&mut ids, &mut links, &mut roles, "b", worktree("a"));
        record_under(&mut ids, &mut links, &mut roles, "c", worktree("b"));
        (ids, links, roles)
    }

    /// A link as an older build wrote it, or with a stored `depth`; returns the child's id.
    fn linked(ids: &mut Ids, links: &mut Links, dir: &str, parent: ParentRef, depth: Option<u8>) {
        let id = *ids.entry(dir.to_string()).or_insert_with(WorktreeId::mint);
        links.insert(
            id,
            ParentLink {
                parent,
                removed: false,
                last_name: String::new(),
                depth,
                role: None,
            },
        );
    }

    fn parent_ref(ids: &Ids, dir: &str) -> ParentRef {
        ParentRef::Worktree(ids[dir])
    }

    fn depths(ids: &Ids, links: &Links, dirs: &[&str]) -> Vec<u8> {
        let v = views(ids, links);
        dirs.iter().map(|d| depth_of(&v, Some(d)).0).collect()
    }

    #[test]
    fn depth_is_zero_at_the_root_one_unlinked_and_parent_plus_one_along_a_chain() {
        let (mut ids, mut links, mut roles) = chain();
        reconcile(
            &mut ids,
            &mut links,
            &mut roles,
            &live(&["a", "b", "c", "solo", "default"]),
        );
        assert_eq!(
            depth_of(&views(&ids, &links), None),
            Depth(0),
            "default is depth 0"
        );
        assert_eq!(
            depths(&ids, &links, &["solo", "default", "a", "b", "c"]),
            [1, 1, 1, 2, 3],
            "unlinked worktrees (a directory named default too) are 1, a chain counts up"
        );
    }

    #[test]
    fn a_stored_depth_wins_over_derivation() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        linked(&mut ids, &mut links, "x", ParentRef::Default, Some(3));
        assert_eq!(
            depths(&ids, &links, &["x"]),
            [3],
            "the stored depth is the depth"
        );
    }

    #[test]
    fn a_legacy_link_whose_parent_was_removed_derives_two() {
        let (mut ids, mut links) = (Ids::new(), Links::new());
        linked(
            &mut ids,
            &mut links,
            "c",
            ParentRef::Worktree(WorktreeId::mint()),
            None,
        );
        assert_eq!(
            depths(&ids, &links, &["c"]),
            [2],
            "a removed parent counts as depth 1"
        );
    }

    #[test]
    fn removing_an_ancestor_leaves_the_stored_depths_unchanged() {
        let (mut ids, mut links, mut roles) = chain();
        reconcile(&mut ids, &mut links, &mut roles, &live(&["b", "c"]));
        assert_eq!(
            depths(&ids, &links, &["b", "c"]),
            [2, 3],
            "after a is removed"
        );
        reconcile(&mut ids, &mut links, &mut roles, &live(&["c", "b2"]));
        assert_eq!(depths(&ids, &links, &["c"]), [3], "after b is renamed away");
    }

    #[test]
    fn a_views_parent_depth_is_the_parents_depth() {
        let (mut ids, mut links, mut roles) = chain();
        let v = views(&ids, &links);
        assert_eq!(
            (v["a"].parent_depth, v["c"].parent_depth),
            (0, 2),
            "root and live parent"
        );
        reconcile(&mut ids, &mut links, &mut roles, &live(&["a", "c"]));
        assert_eq!(
            views(&ids, &links)["c"].parent_depth,
            2,
            "removed: stored − 1"
        );
        let (mut ids, mut links) = (Ids::new(), Links::new());
        linked(
            &mut ids,
            &mut links,
            "x",
            ParentRef::Worktree(WorktreeId::mint()),
            None,
        );
        links.values_mut().for_each(|l| l.removed = true);
        assert_eq!(
            views(&ids, &links)["x"].parent_depth,
            1,
            "removed, nothing stored"
        );
    }

    #[test]
    fn reconcile_backfills_every_link_without_a_depth() {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        linked(&mut ids, &mut links, "a", ParentRef::Default, None);
        let a = parent_ref(&ids, "a");
        linked(&mut ids, &mut links, "b", a, None);
        assert!(
            reconcile(&mut ids, &mut links, &mut roles, &live(&["a", "b"])),
            "a backfill is a change"
        );
        let stored: Vec<_> = ["a", "b"].iter().map(|d| links[&ids[*d]].depth).collect();
        assert_eq!(stored, [Some(1), Some(2)], "derived depths are stored");
    }

    #[test]
    fn forgetting_a_parent_before_the_first_refresh_keeps_the_descendants_depths() {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        linked(&mut ids, &mut links, "a", ParentRef::Default, None);
        for (child, parent) in [("b", "a"), ("c", "b"), ("d", "c")] {
            let p = parent_ref(&ids, parent);
            linked(&mut ids, &mut links, child, p, None);
        }
        forget(&mut ids, &mut links, &mut roles, "b");
        assert_eq!(
            depths(&ids, &links, &["c", "d"]),
            [3, 4],
            "backfilled before b went"
        );
    }

    #[test]
    fn no_known_parent_is_never_refused() {
        assert_eq!(
            place(None, &BTreeMap::new(), max(1)),
            Ok(None),
            "depth 1, any maximum"
        );
    }

    #[test]
    fn place_admits_up_to_the_maximum_and_refuses_one_beyond() {
        let (ids, links, _) = chain();
        let v = views(&ids, &links);
        let admitted = place(Some(worktree("b")), &v, max(3)).unwrap().unwrap();
        assert_eq!(
            admitted.depth(),
            Depth(3),
            "parent depth 2 + 1 == max is admitted"
        );
        let refused = place(Some(worktree("c")), &v, max(3)).unwrap_err();
        assert_eq!(
            (refused.attempted, refused.max),
            (Depth(4), max(3)),
            "parent depth 3 + 1 > max is refused with the attempted depth"
        );
        let top = place(Some(ParentChoice::Default), &v, max(1))
            .unwrap()
            .unwrap();
        assert_eq!(
            top.depth(),
            Depth(1),
            "default's child is depth 1 under max 1"
        );
    }

    #[test]
    fn record_stores_the_placed_depth_and_still_refuses_self_parenting() {
        let (mut ids, mut links, mut roles) = chain();
        assert_eq!(
            links[&ids["c"]].depth,
            Some(3),
            "the admitted depth is on the link"
        );
        let own = place(Some(worktree("x")), &views(&ids, &links), max(4)).unwrap();
        record(&mut ids, &mut links, &mut roles, "x", own.as_ref());
        assert!(
            !links.contains_key(&ids["x"]),
            "a worktree is never its own parent"
        );
    }

    // Spec 2414: the stored role beside the depth.

    fn coordinator_link(ids: &mut Ids, links: &mut Links, dir: &str, depth: u8) {
        linked(ids, links, dir, ParentRef::Default, Some(depth));
        links.get_mut(&ids[dir]).unwrap().role = Some(Role::Coordinator);
    }

    #[test]
    fn record_stores_a_worker_and_the_placed_depth_on_the_link() {
        let (ids, links, _) = chain();
        let stored: Vec<_> = ["a", "b", "c"]
            .iter()
            .map(|d| (links[&ids[*d]].role, links[&ids[*d]].depth))
            .collect();
        assert_eq!(
            stored,
            [
                (Some(Role::Worker), Some(1)),
                (Some(Role::Worker), Some(2)),
                (Some(Role::Worker), Some(3))
            ],
            "what place admitted is what the link stores"
        );
    }

    #[test]
    fn backfill_stores_the_migration_role_and_retiring_or_renaming_a_parent_keeps_role_and_depth() {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        linked(&mut ids, &mut links, "a", ParentRef::Default, None);
        let p = parent_ref(&ids, "a");
        linked(&mut ids, &mut links, "b", p, None);
        assert!(reconcile(
            &mut ids,
            &mut links,
            &mut roles,
            &live(&["a", "b"])
        ));
        let stored =
            |links: &Links, ids: &Ids, d: &str| (links[&ids[d]].role, links[&ids[d]].depth);
        assert_eq!(stored(&links, &ids, "b"), (Some(Role::Worker), Some(2)));
        // A rename moves the id to a new directory name: the child's role and depth stay.
        let a = ids.remove("a").unwrap();
        ids.insert("a2".into(), a);
        reconcile(&mut ids, &mut links, &mut roles, &live(&["a2", "b"]));
        assert_eq!(stored(&links, &ids, "b"), (Some(Role::Worker), Some(2)));
        // Deleting the parent tombstones the link and keeps both.
        forget(&mut ids, &mut links, &mut roles, "a2");
        assert_eq!(stored(&links, &ids, "b"), (Some(Role::Worker), Some(2)));
    }

    #[test]
    fn a_worktree_recorded_with_no_placement_gets_a_role_entry_that_retire_forget_and_reconcile_prune(
    ) {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        record(&mut ids, &mut links, &mut roles, "w", None);
        assert_eq!(
            roles.get(&ids["w"]),
            Some(&Standing::worker(Depth(1))),
            "the app path records a worker at depth 1"
        );
        assert!(links.is_empty(), "and still no link");
        // Recording the name again retires the stale id, and with it its entry.
        let stale = ids["w"];
        record(&mut ids, &mut links, &mut roles, "w", None);
        assert!(!roles.contains_key(&stale) && roles.len() == 1, "{roles:?}");
        forget(&mut ids, &mut links, &mut roles, "w");
        assert!(roles.is_empty(), "forget drops the entry");
        // An entry whose worktree is gone is pruned by a refresh.
        roles.insert(WorktreeId::mint(), Standing::worker(Depth(1)));
        assert!(reconcile(&mut ids, &mut links, &mut roles, &live(&[])));
        assert!(roles.is_empty(), "reconcile prunes an orphan");
        record(&mut ids, &mut links, &mut roles, "v", None);
        reconcile(&mut ids, &mut links, &mut roles, &live(&[]));
        assert!(roles.is_empty(), "a worktree that vanished loses its entry");
    }

    #[test]
    fn standing_of_reads_the_link_then_the_role_entry_then_the_worker_default() {
        let (mut ids, mut links, mut roles) = chain();
        assert_eq!(
            standing_of(&ids, &links, &roles, "c"),
            Standing::worker(Depth(3)),
            "a recorded link"
        );
        coordinator_link(&mut ids, &mut links, "k", 2);
        assert_eq!(
            standing_of(&ids, &links, &roles, "k"),
            Standing::stored(Role::Coordinator, Depth(2)),
            "a stored role is reported as stored"
        );
        record(&mut ids, &mut links, &mut roles, "w", None);
        roles.insert(ids["w"], Standing::stored(Role::Coordinator, Depth(1)));
        assert_eq!(
            standing_of(&ids, &links, &roles, "w"),
            Standing::stored(Role::Coordinator, Depth(1)),
            "a role-only record"
        );
        // Old data: a link with neither role nor depth, and a worktree known only by its id.
        let p = parent_ref(&ids, "a");
        linked(&mut ids, &mut links, "old", p, None);
        ids.insert("bare".into(), WorktreeId::mint());
        assert_eq!(
            (
                standing_of(&ids, &links, &roles, "old"),
                standing_of(&ids, &links, &roles, "bare"),
                standing_of(&ids, &links, &roles, "unknown"),
            ),
            (
                Standing::worker(Depth(2)),
                Standing::worker(Depth(1)),
                Standing::worker(Depth(1))
            ),
            "worker at the derived depth"
        );
        let all = standings(&ids, &links, &roles);
        assert_eq!(all["c"], Standing::worker(Depth(3)));
        assert_eq!(all.len(), ids.len(), "one for every worktree with an id");
    }

    #[test]
    fn a_role_entry_does_not_make_a_link_less_worktree_recorded() {
        let (mut ids, mut links, mut roles) = (Ids::new(), Links::new(), Roles::new());
        record(&mut ids, &mut links, &mut roles, "w", None);
        let views = views(&ids, &links);
        assert!(views.is_empty(), "no link, no view");
        let n = neighbourhood(&live(&["w"]), &views, Some("w"));
        assert_eq!(
            n.parent,
            Some(ParentSide::Known {
                name: "default".into(),
                recorded: false,
                root: true
            }),
            "still the implicit default parent"
        );
        let root = neighbourhood(&live(&["w"]), &views, None);
        assert_eq!(
            root.children,
            [Child {
                name: "w".into(),
                implicit: true
            }]
        );
    }

    // Spec 1857 FR-018 (BUG-2600): adoption.

    fn adopt_now(
        (ids, links, roles): &mut (Ids, Links, Roles),
        dir: &str,
        choice: ParentChoice,
        limit: i64,
    ) -> Result<BTreeMap<String, Depth>, AdoptRefusal> {
        let asked = check_adoption(ids, links, dir, &choice, max(limit))?;
        adopt(ids, links, roles, dir, asked, &choice, max(limit))
    }

    /// `default` → a → b → c with `a` gone, so `b` is an orphan with a child; `top` has no parent.
    fn orphaned() -> (Ids, Links, Roles) {
        let (mut ids, mut links, mut roles) = chain();
        record(&mut ids, &mut links, &mut roles, "top", None);
        forget(&mut ids, &mut links, &mut roles, "a");
        (ids, links, roles)
    }

    #[test]
    fn an_adopted_worktree_keeps_its_id_role_and_children_and_moves_their_depths() {
        let mut maps = orphaned();
        let id = maps.0["b"];
        maps.1.get_mut(&id).unwrap().role = Some(Role::Coordinator);
        assert_eq!(depths(&maps.0, &maps.1, &["b", "c"]), [2, 3]);

        let moved = adopt_now(&mut maps, "b", ParentChoice::Default, 3).unwrap();

        assert_eq!(
            moved,
            BTreeMap::from([("b".into(), Depth(1)), ("c".into(), Depth(2))])
        );
        let (ids, links, roles) = &maps;
        assert_eq!(ids["b"], id);
        let views = views(ids, links);
        assert_eq!(name_of(&views, "b"), ("default".into(), ParentState::Known));
        assert_eq!(name_of(&views, "c"), ("b".into(), ParentState::Known));
        assert_eq!(depths(ids, links, &["b", "c"]), [1, 2]);
        assert_eq!(
            standing_of(ids, links, roles, "b").role(),
            Role::Coordinator
        );
    }

    #[test]
    fn a_worktree_that_never_had_a_parent_is_adopted_and_survives_a_reconcile() {
        let mut maps = orphaned();
        adopt_now(&mut maps, "top", worktree("b"), 3).unwrap();
        let (ids, links, roles) = &mut maps;
        assert!(
            roles.is_empty(),
            "the standing moved to the link: {roles:?}"
        );
        reconcile(ids, links, roles, &live(&["b", "c", "top"]));
        assert_eq!(
            name_of(&views(ids, links), "top"),
            ("b".into(), ParentState::Known)
        );
        assert_eq!(depths(ids, links, &["top"]), [3]);
    }

    /// Git creates the worktree between the placement and the record, and an adoption can move the
    /// parent meanwhile.
    #[test]
    fn a_worktree_placed_before_its_parent_was_adopted_is_recorded_at_the_depth_it_has_now() {
        let mut maps = orphaned();
        let placed = place(Some(worktree("c")), &views(&maps.0, &maps.1), max(4)).unwrap();
        assert_eq!(placed.as_ref().unwrap().depth(), Depth(4));

        adopt_now(&mut maps, "b", ParentChoice::Default, 4).unwrap();
        let (ids, links, roles) = &mut maps;
        let recorded = record(ids, links, roles, "d", placed.as_ref());

        assert_eq!(recorded, Depth(3));
        assert_eq!(depths(ids, links, &["d"]), [3]);
    }

    #[test]
    fn every_refused_adoption_leaves_the_maps_unchanged() {
        let too_deep = |dir: &str, depth: u8, limit: i64| {
            AdoptRefusal::TooDeep(DepthRefusal {
                attempted: Depth(depth),
                max: max(limit),
                target: RefusalTarget::Adopted(dir.into()),
            })
        };
        for (dir, choice, limit, want) in [
            (
                "gone",
                ParentChoice::Default,
                3,
                AdoptRefusal::UnknownWorktree,
            ),
            (
                "c",
                ParentChoice::Default,
                3,
                AdoptRefusal::HasParent("b".into()),
            ),
            ("b", worktree("a"), 3, AdoptRefusal::UnknownParent),
            ("b", worktree("b"), 3, AdoptRefusal::Itself),
            ("b", worktree("c"), 3, AdoptRefusal::Below),
            ("top", worktree("c"), 3, too_deep("top", 4, 3)),
            // Only the descendant is too deep: `b` itself would be at 2.
            ("b", worktree("top"), 2, too_deep("c", 3, 2)),
        ] {
            let mut maps = orphaned();
            let before = maps.clone();
            assert_eq!(
                adopt_now(&mut maps, dir, choice.clone(), limit),
                Err(want),
                "{dir} under {choice:?}"
            );
            assert_eq!(maps, before, "{dir} under {choice:?}");
        }
    }

    #[test]
    fn an_adoption_of_a_recreated_worktree_or_parent_is_refused_as_changed() {
        for recreated in ["b", "top"] {
            let mut maps = orphaned();
            let (ids, links, roles) = &mut maps;
            let asked = check_adoption(ids, links, "b", &worktree("top"), max(3)).unwrap();
            record(ids, links, roles, recreated, None);
            let before = links.clone();
            assert_eq!(
                adopt(ids, links, roles, "b", asked, &worktree("top"), max(3)),
                Err(AdoptRefusal::Changed),
                "{recreated}"
            );
            assert_eq!(*links, before);
        }
    }
}
