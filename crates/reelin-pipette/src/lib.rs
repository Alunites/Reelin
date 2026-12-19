//! Pipette de l'habillage (demande du 19/12/2026) : prendre une couleur n'importe où à l'écran.
//!
//! - Mac : la loupe du système (`NSColorSampler`, AppKit, macOS 10.15 et plus), sans
//!   autorisation d'enregistrement de l'écran ; la couleur arrive par `fini`.
//! - Windows : la couleur du point sous la souris (`GetCursorPos`, `GetPixel` sur l'écran, GDI),
//!   lue aussi souvent que l'app le veut ; la loupe est dessinée par Reelin.
//! - Ailleurs : rien (`MODE` vaut `Mode::Aucune`).

/// Comment la pipette marche sur ce système.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// La loupe du système, qui rend une couleur (Mac).
    Systeme,
    /// La couleur sous la souris, lue par l'app (Windows).
    SousLaSouris,
    Aucune,
}

#[cfg(target_os = "macos")]
pub const MODE: Mode = Mode::Systeme;
#[cfg(windows)]
pub const MODE: Mode = Mode::SousLaSouris;
#[cfg(not(any(target_os = "macos", windows)))]
pub const MODE: Mode = Mode::Aucune;

/// `#RRVVBB` d'une couleur.
pub fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

/// Mac : montre la loupe du système ; `fini` reçoit la couleur choisie (sRGB), ou `None` si
/// la personne a annulé. À appeler sur le fil principal. Ailleurs : `fini(None)` tout de suite.
pub fn echantillonner(fini: impl FnOnce(Option<[u8; 3]>) + Send + 'static) {
    #[cfg(target_os = "macos")]
    mac::echantillonner(Box::new(fini));
    #[cfg(not(target_os = "macos"))]
    fini(None);
}

/// Windows : la couleur du point de l'écran sous la souris. Ailleurs : `None`.
pub fn sous_la_souris() -> Option<[u8; 3]> {
    #[cfg(windows)]
    return win::sous_la_souris();
    #[cfg(not(windows))]
    None
}

#[cfg(target_os = "macos")]
mod mac {
    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace};
    use std::sync::Mutex;

    type Fini = Box<dyn FnOnce(Option<[u8; 3]>) + Send>;

    pub fn echantillonner(fini: Fini) {
        if MainThreadMarker::new().is_none() {
            fini(None);
            return;
        }
        let fini = Mutex::new(Some(fini));
        let bloc = RcBlock::new(move |couleur: *mut NSColor| {
            // SAFETY : AppKit passe une couleur valide pendant l'appel, ou nul si annulé.
            let rgb = unsafe { couleur.as_ref() }.and_then(srgb);
            if let Some(f) = fini.lock().ok().and_then(|mut f| f.take()) {
                f(rgb);
            }
        });
        // AppKit garde la loupe et le bloc jusqu'à la fin de la session (documentation de
        // `showSamplerWithSelectionHandler:`), puis appelle le bloc sur le fil principal.
        let loupe = NSColorSampler::new();
        // SAFETY : appelé sur le fil principal (vérifié ci-dessus), bloc de la bonne signature.
        unsafe { loupe.showSamplerWithSelectionHandler(&bloc) };
    }

    fn srgb(c: &NSColor) -> Option<[u8; 3]> {
        let c = c.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
        let v = |x: f64| (x.clamp(0., 1.) * 255.).round() as u8;
        Some([
            v(c.redComponent()),
            v(c.greenComponent()),
            v(c.blueComponent()),
        ])
    }
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{CLR_INVALID, GetDC, GetPixel, ReleaseDC};
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    pub fn sous_la_souris() -> Option<[u8; 3]> {
        let mut p = POINT { x: 0, y: 0 };
        // SAFETY : appels GDI documentés ; le contexte de l'écran est rendu aussitôt.
        unsafe {
            if GetCursorPos(&mut p) == 0 {
                return None;
            }
            let dc = GetDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let c = GetPixel(dc, p.x, p.y);
            ReleaseDC(std::ptr::null_mut(), dc);
            if c == CLR_INVALID {
                return None;
            }
            // COLORREF : 0x00BBGGRR.
            Some([
                (c & 0xFF) as u8,
                ((c >> 8) & 0xFF) as u8,
                ((c >> 16) & 0xFF) as u8,
            ])
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hex() {
        assert_eq!(super::hex([0x15, 0x32, 0x29]), "#153229");
    }
}
