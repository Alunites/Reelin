//! The profile's picture and a member's (D-101): the photo or the initials; a member's photo
//! chosen by an admin.

use crate::app::{Session, SocleApp};
use crate::i18n::tr;
use crate::theme::*;
use crate::ui::*;
use cleis_core::org::MemberView;
use cleis_core::settings::Profile;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, PathPromptOptions, div, px};

/// Side of the profile photo (a 96 px JPEG weighs about 5 KB; the server keeps 24 KB at most).
const PHOTO_SIDE: u32 = 96;

/// The profile shown: the one set here, else what an organization knows.
pub fn effective(s: &Session) -> Profile {
    let mut p = s.prefs.profile.clone();
    if p.name.trim().is_empty()
        && let Some(m) = s.all_orgs().find_map(|o| o.me())
    {
        p.name = m.name.clone();
        if p.email.is_empty() {
            p.email = m.email.clone();
        }
    }
    p
}

/// The round picture: the photo, the initials, or the person sign.
pub fn picture(t: &Tokens, p: &Profile, size: f32) -> Div {
    person(t, &p.initials(), p.photo.as_deref(), size)
}

/// A person's picture from initials and an optional photo (members, the profile).
pub fn person(t: &Tokens, initials: &str, photo: Option<&str>, size: f32) -> Div {
    match photo.and_then(photo_image) {
        Some(img) => div()
            .flex_none()
            .size(px(size))
            .rounded_full()
            .overflow_hidden()
            .border_1()
            .border_color(t.line_strong)
            .child(gpui_kit::img(img).size(px(size)).rounded_full()),
        None if initials.is_empty() => {
            avatar(t, "", size).child(icon("user", size * 0.55, t.text_muted))
        }
        None => avatar(t, initials, size),
    }
}

/// A member's picture: its photo (D-101) or its initials.
pub fn member(t: &Tokens, m: &MemberView, size: f32) -> Div {
    person(t, &crate::org::initials(&m.name), m.photo.as_deref(), size)
}

impl SocleApp {
    /// 07/12/2026: an administrator's photo for a member (a picture file, centred square,
    /// 96 px), sent to the organization at once.
    pub fn pick_member_photo(&mut self, member: cleis_core::MemberId, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Choose a photo…").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.member_photo_from(member, &p, cx))
                    .ok();
            }
        })
        .detach();
    }

    pub fn member_photo_from(
        &mut self,
        member: cleis_core::MemberId,
        path: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        let r = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|b| super::contacts::portrait_of(&b, PHOTO_SIDE));
        match r {
            Ok(url) => self.org_member(
                cleis_core::org::MemberChange {
                    member,
                    photo: Some(url),
                    ..Default::default()
                },
                cx,
            ),
            Err(err) => self.toast(crate::trf!("Photo not read: {}", err), cx),
        }
    }
}
