//! Ctrl+Z et Ctrl+Maj+Z dans les Contacts (repris de Cleis) : le dernier changement (contacts,
//! colonnes, dossier) revient d'un bloc, puis se refait.

use crate::app::{FolderStep, RecordStep, SocleApp, Was};
use crate::i18n::tr;
use gpui_kit::Context;

impl SocleApp {
    /// Copy of an item ("Figma copy"), without its password history or links.
    /// Ctrl+Z (`redo`: Ctrl+Shift+Z) in the Vault and the Contacts (D-161): the last change of
    /// items or contacts undone, the records put back as they were. Returns whether one was.
    pub fn records_undo(&mut self, redo: bool, cx: &mut Context<Self>) -> bool {
        let Some(s) = self.session() else {
            return false;
        };
        let stack = if redo {
            &mut s.redo_records
        } else {
            &mut s.undo_records
        };
        let Some(mut step) = stack.pop() else {
            return false;
        };
        // Said in the message: what came back or went (one name, or how many).
        let what = match (&step.folder, step.contacts.len()) {
            (Some(FolderStep::Deleted(info, _)), _) => Some(info.name.clone()),
            (
                Some(FolderStep::Made(id) | FolderStep::Renamed(id, _) | FolderStep::Icon(id, _)),
                _,
            ) => s
                .spaces
                .iter()
                .find(|x| x.id == *id)
                .map(|x| x.name.clone()),
            (None, 0) => step.columns.is_some().then(|| tr("columns").to_owned()),
            (None, 1) => {
                let id = step.contacts[0].0;
                s.contacts
                    .iter()
                    .chain(s.contact_trash.iter())
                    .find(|c| c.id == id)
                    .map(|c| c.display_name())
                    .or_else(|| match &step.contacts[0].1 {
                        Was::Live(c) | Was::Trashed(c) => Some(c.display_name()),
                        Was::Missing => None,
                    })
            }
            (None, n) => Some(crate::i18n::plural(n, "{} contact", "{} contacts")),
        };
        // What is there now, for the other way.
        let mut back = RecordStep {
            contacts: step
                .contacts
                .iter()
                .map(|(id, _)| (*id, s.was_contact(*id)))
                .collect(),
            tab: step.tab,
            ..Default::default()
        };
        s.quiet_steps = true;
        let mut failed = None;
        // Audit of 09/12 (bug 5): columns as they were saved.
        let mut save_cols = false;
        if let Some(cols) = step.columns.take() {
            back.columns = Some(std::mem::replace(&mut s.columns, cols));
            save_cols = true;
        }
        // A folder: made again (its contents back in it), deleted, renamed, its icon.
        let mut after_folder: Option<FolderStep> = None;
        let mut reload = false;
        match step.folder.take() {
            Some(FolderStep::Made(id)) => {
                if let Some(info) = s.spaces.iter().find(|x| x.id == id).cloned() {
                    let home = super::folders::contacts_home(s, id)
                        .unwrap_or_else(|| s.vault.home_space());
                    for c in s.contacts.iter().chain(s.contact_trash.iter()) {
                        if c.space == id && !back.contacts.iter().any(|(x, _)| *x == c.id) {
                            back.contacts.push((c.id, s.was_contact(c.id)));
                        }
                    }
                    match s.vault.delete_space(id, home) {
                        Ok(_) => {
                            back.folder = Some(FolderStep::Deleted(info, home));
                            if s.contacts_ui.filter == super::contacts::ContactFilter::Folder(id) {
                                s.contacts_ui.filter = super::contacts::ContactFilter::All;
                            }
                            reload = true;
                        }
                        Err(e) => failed = Some(e.to_string()),
                    }
                }
            }
            Some(FolderStep::Deleted(info, _home)) => {
                match s
                    .vault
                    .create_space(&info.name, info.kind, info.mode, info.for_contacts)
                {
                    Ok(new) => {
                        if info.icon.is_some() {
                            let _ = s.vault.set_space_icon(new, info.icon.as_deref());
                        }
                        // Its contents go back in it (the folder has a new id).
                        let to_new = |sp: &mut cleis_core::SpaceId| {
                            if *sp == info.id {
                                *sp = new;
                            }
                        };
                        for (_, w) in step.contacts.iter_mut() {
                            if let Was::Live(c) | Was::Trashed(c) = w {
                                to_new(&mut c.space);
                            }
                        }
                        back.folder = Some(FolderStep::Made(new));
                        reload = true;
                    }
                    Err(e) => failed = Some(e.to_string()),
                }
            }
            Some(FolderStep::Renamed(id, old)) => {
                if let Some(cur) = s.spaces.iter().find(|x| x.id == id).map(|x| x.name.clone()) {
                    back.folder = Some(FolderStep::Renamed(id, cur));
                    after_folder = Some(FolderStep::Renamed(id, old));
                }
            }
            Some(FolderStep::Icon(id, old)) => {
                let cur = s
                    .spaces
                    .iter()
                    .find(|x| x.id == id)
                    .and_then(|x| x.icon.clone());
                back.folder = Some(FolderStep::Icon(id, cur));
                after_folder = Some(FolderStep::Icon(id, old));
            }
            None => {}
        }
        for (id, was) in step.contacts {
            let live = s.contacts.iter().position(|c| c.id == id);
            let gone = s.contact_trash.iter().position(|c| c.id == id);
            let r = match was {
                Was::Missing => {
                    s.contacts.retain(|c| c.id != id);
                    s.contact_trash.retain(|c| c.id != id);
                    if live.is_some() || gone.is_some() {
                        s.vault.purge_contact(id).map(|_| ())
                    } else {
                        Ok(())
                    }
                }
                Was::Live(c) => {
                    let r = if gone.is_some() {
                        s.vault.restore_contact(id).map(|_| ())
                    } else {
                        Ok(())
                    }
                    .and_then(|()| s.vault.put_contact(&c));
                    s.contact_trash.retain(|x| x.id != id);
                    match live {
                        Some(i) => s.contacts[i] = c,
                        None => s.contacts.push(c),
                    }
                    r
                }
                Was::Trashed(c) => {
                    let r = s
                        .vault
                        .put_contact(&c)
                        .and_then(|()| s.vault.delete_contact(id).map(|_| ()));
                    s.contacts.retain(|x| x.id != id);
                    s.contact_trash.retain(|x| x.id != id);
                    s.contact_trash.push(c);
                    r
                }
            };
            if let Err(e) = r {
                failed = Some(e.to_string());
            }
        }
        if reload {
            let _ = crate::app::reload(s);
            s.vault_name = None;
        }
        if redo {
            s.undo_records.push(back);
        } else {
            s.redo_records.push(back);
        }
        // The inspectors' boxes are made again from the records.
        s.contacts_ui.editor = None;
        if s.selected_contact
            .is_some_and(|id| !s.contacts.iter().any(|c| c.id == id))
        {
            s.selected_contact = None;
        }
        if save_cols {
            self.save_columns(cx);
        }
        match after_folder {
            Some(FolderStep::Renamed(id, name)) => self.renommer_dossier(id, name, cx),
            Some(FolderStep::Icon(id, icon)) => self.set_space_icon(id, icon.as_deref(), cx),
            _ => {}
        }
        let Some(s) = self.session() else {
            return true;
        };
        s.quiet_steps = false;
        s.toast = Some(match (failed, what) {
            (Some(e), _) => crate::trf!("Not saved: {}", e).into(),
            (None, Some(w)) if redo => crate::trf!("Redone: {}", w).into(),
            (None, Some(w)) => crate::trf!("Undone: {}", w).into(),
            (None, None) if redo => tr("Redone").into(),
            (None, None) => tr("Undone").into(),
        });
        cx.notify();
        true
    }
}
