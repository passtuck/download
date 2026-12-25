use crate::app::feedback::toast;
use crate::app::state::{state, FAVORITES};
use crate::features::approvals::APPROVALS;
use crate::features::items::detail::open_item;
use crate::features::items::list::load;
use crate::features::navigation::open_view;
use crate::features::pictures::icon_key;
use crate::i18n::t;
use crate::presentation::icons::icon;
use crate::presentation::models::model;
use crate::presentation::{entry, palette};
use crate::{App, NavRow, TreeKind, TreeRow};
use passtuck_core::vault::{item, Folder};

pub fn show_nav(app: &App) {
    let rows = state(|s| {
        let org = &s.vault.org;
        let can = |p: &str| org.perms.iter().any(|x| x == p);
        let all = [
            (
                "team",
                "ws.team",
                "users",
                ["members.add", "members.remove", "members.assign", "roles.manage", "team.settings"].iter().any(|p| can(p)),
            ),
            (APPROVALS, "chg.nav", "check", org.require_approval || org.pending_approvals > 0),
            ("report", "rep.nav", "shield", !org.id.is_empty()),
            ("trash", "ws.trash", "trash", !org.id.is_empty()),
            ("log", "ws.log", "list", can("log.view")),
        ];
        let shown = all.into_iter().filter(|(.., show)| *show);
        shown
            .map(|(id, label, i, _)| NavRow {
                id: id.into(),
                label: t(label).into(),
                icon: icon(i),
                count: if id == APPROVALS { org.pending_approvals } else { 0 },
            })
            .collect()
    });
    app.set_nav(model(rows));
}

pub fn show_tree(app: &App) {
    let rows = state(|s| {
        let row = |kind, height: f32| TreeRow { kind, height, ..TreeRow::default() };
        let mut rows = vec![
            TreeRow {
                create: s.vault.can_create_folders(),
                ..row(TreeKind::Head, if s.vault.can_create_folders() { 34.5 } else { 24.15 })
            },
            TreeRow {
                create: false,
                count: s.vault.favorites.len() as i32,
                active: s.view == FAVORITES,
                id: FAVORITES.into(),
                name: t("fav.title").into(),
                ..row(TreeKind::Favorites, 33.0)
            },
        ];
        let add_folder = |rows: &mut Vec<TreeRow>, f: &Folder, nested: bool| {
            let open = s.open.contains(&f.id);
            let indent = if nested { 12.75 } else { 0.0 };
            let gap = if nested { 0.0 } else { 1.0 };
            let active = s.view == f.id && !(open && s.item.is_some());
            let folder = TreeRow {
                id: f.id.as_str().into(),
                folder: f.id.as_str().into(),
                name: f.name.as_str().into(),
                indent,
                open,
                active,
                locked: f.key.is_none(),
                manage: f.can("manage"),
                drag: f.can("manage"),
                restricted: f.restricted,
                rotate: f.rotate,
                submitted: f.submitted,
                ..row(TreeKind::Folder, if open { 33.0 } else { 32.0 + gap })
            };
            rows.push(folder);
            if !open {
                return;
            }
            let items = s.items.get(&f.id);
            let count = items.map_or(0, Vec::len);
            if count == 0 {
                let name = if items.is_none() { t("common.loading") } else { t("ws.folderEmpty") };
                rows.push(TreeRow { name: name.into(), indent: indent + 12.0, ..row(TreeKind::Empty, 26.7 + gap) });
            }
            for (n, i) in items.into_iter().flatten().enumerate() {
                let (tile, ink) = palette::tile(&i.meta.name);
                rows.push(TreeRow {
                    id: i.id.as_str().into(),
                    folder: f.id.as_str().into(),
                    name: i.meta.name.as_str().into(),
                    letter: palette::letter(&i.meta.name).into(),
                    brand: entry::brand(&i.meta).into(),
                    tile,
                    ink,
                    picture: icon_key(item::icon_domain(&i.meta)).into(),
                    indent: indent + 36.34,
                    active: s.view == f.id && s.item.as_ref() == Some(&i.id),
                    drag: f.can("delete"),
                    faded: s.moves.fades(&i.id),
                    flag: if i.pending.is_some() {
                        "pending"
                    } else if i.rotate {
                        "rotate"
                    } else {
                        ""
                    }
                    .into(),
                    ..row(TreeKind::Item, if n + 1 == count { 32.0 + gap } else { 29.0 })
                });
            }
        };
        let folders = &s.vault.folders;
        folders.iter().filter(|f| f.group.is_none()).for_each(|f| add_folder(&mut rows, f, false));
        for g in &s.vault.groups {
            let open = s.open.contains(&g.id);
            rows.push(TreeRow {
                id: g.id.as_str().into(),
                name: g.name.as_str().into(),
                open,
                active: s.view == g.id,
                manage: g.can("manage"),
                create: s.vault.can_create_folders() || g.can("manage"),
                restricted: g.restricted,
                ..row(TreeKind::Group, if open { 37.25 } else { 38.25 })
            });
            if !open {
                continue;
            }
            let mut inside = folders.iter().filter(|f| f.group.as_ref() == Some(&g.id)).peekable();
            if inside.peek().is_none() {
                rows.push(TreeRow { name: t("ws.groupEmpty").into(), ..row(TreeKind::Empty, 27.7) });
            }
            inside.for_each(|f| add_folder(&mut rows, f, true));
            if let Some(last) = rows.last_mut() {
                last.height += 1.0;
            }
        }
        if folders.is_empty() && s.vault.groups.is_empty() {
            rows.push(TreeRow { name: t("ws.noFolders").into(), indent: -15.75, ..row(TreeKind::Empty, 27.7) });
        }
        rows
    });
    app.set_tree(model(rows));
}

pub fn toggle(app: &App, id: &str) {
    let folder = state(|s| {
        if !s.open.remove(id) {
            s.open.insert(id.into());
            return s.vault.folders.iter().any(|f| f.id == id);
        }
        false
    });
    if folder {
        load(app, id);
    }
    show_tree(app);
}

pub fn open_row(app: &App, row: &TreeRow) {
    match row.kind {
        TreeKind::Item => {
            if state(|s| s.view != row.folder.as_str()) {
                open_view(app, &row.folder);
            }
            app.set_reading(true);
            open_item(app, &row.id);
        }
        TreeKind::Folder if row.locked => toast(app, &t("err.no_project_access")),
        _ => open_view(app, &row.id),
    }
}
