//! Fichiers que le système demande d'ouvrir pendant que l'app tourne.
//!
//! Windows et Linux passent le fichier en argument au lancement (main.rs).
//! macOS, lui, envoie un « événement Apple » (`odoc`) quand on double-clique
//! un .board dans le Finder ou qu'on choisit « Ouvrir avec SKEMZ », que l'app
//! soit déjà ouverte ou non. La boîte à outils de fenêtres (winit) ne le
//! transmet pas : on l'écoute nous-mêmes et on range les chemins ici, l'app
//! les prend à chaque image.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static FILES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CTX: OnceLock<egui::Context> = OnceLock::new();

/// Le contexte egui, pour réveiller l'app quand un fichier arrive.
pub fn set_context(ctx: &egui::Context) {
    let _ = CTX.set(ctx.clone());
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn push(p: PathBuf) {
    if let Ok(mut f) = FILES.lock() {
        f.push(p);
    }
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

/// Fichiers en attente (vide la file).
pub fn take() -> Vec<PathBuf> {
    FILES.lock().map(|mut f| std::mem::take(&mut *f)).unwrap_or_default()
}

/// À appeler avant de lancer la boucle de l'app.
#[cfg(target_os = "macos")]
pub fn install() {
    mac::install();
}

#[cfg(not(target_os = "macos"))]
pub fn install() {}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{AllocAnyThread, class, define_class, msg_send, sel};
    use std::ffi::{CStr, c_char};
    use std::path::PathBuf;

    /// Codes à quatre lettres des événements Apple.
    const K_CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
    const K_AE_OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
    const KEY_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "SkemzOuvreurDeFichiers"]
        struct Ouvreur;

        impl Ouvreur {
            /// Juste avant la fin du lancement : c'est le moment prévu par
            /// Apple pour remplacer le traitement par défaut de `odoc`, et
            /// recevoir aussi le fichier qui a provoqué le lancement.
            #[unsafe(method(skemzWillFinish:))]
            fn will_finish(&self, _note: &AnyObject) {
                unsafe {
                    let mgr: Retained<AnyObject> = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
                    let _: () = msg_send![
                        &*mgr,
                        setEventHandler: self,
                        andSelector: sel!(skemzOpen:withReply:),
                        forEventClass: K_CORE_EVENT_CLASS,
                        andEventID: K_AE_OPEN_DOCUMENTS
                    ];
                }
            }

            #[unsafe(method(skemzOpen:withReply:))]
            fn open(&self, event: &AnyObject, _reply: &AnyObject) {
                for p in unsafe { paths(event) } {
                    super::push(p);
                }
            }
        }
    );

    /// Chemins contenus dans un événement `odoc` (une liste d'URL de fichiers).
    unsafe fn paths(event: &AnyObject) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let list: Option<Retained<AnyObject>> = unsafe { msg_send![event, paramDescriptorForKeyword: KEY_DIRECT_OBJECT] };
        let Some(list) = list else { return out };
        let n: isize = unsafe { msg_send![&*list, numberOfItems] };
        let items: Vec<Retained<AnyObject>> = if n > 0 {
            (1..=n).filter_map(|i| unsafe { msg_send![&*list, descriptorAtIndex: i] }).collect()
        } else {
            vec![list]
        };
        for d in items {
            let url: Option<Retained<AnyObject>> = unsafe { msg_send![&*d, fileURLValue] };
            let Some(url) = url else { continue };
            let path: Option<Retained<AnyObject>> = unsafe { msg_send![&*url, path] };
            let Some(path) = path else { continue };
            let c: *const c_char = unsafe { msg_send![&*path, UTF8String] };
            if !c.is_null() {
                let s = unsafe { CStr::from_ptr(c) }.to_string_lossy().into_owned();
                out.push(PathBuf::from(s));
            }
        }
        out
    }

    pub fn install() {
        unsafe {
            let obj: Retained<Ouvreur> = msg_send![Ouvreur::alloc(), init];
            let name: Retained<AnyObject> =
                msg_send![class!(NSString), stringWithUTF8String: c"NSApplicationWillFinishLaunchingNotification".as_ptr()];
            let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
            let _: () = msg_send![
                &*center,
                addObserver: &*obj,
                selector: sel!(skemzWillFinish:),
                name: &*name,
                object: std::ptr::null::<AnyObject>()
            ];
            // Le centre de notifications ne retient pas l'observateur : il
            // doit vivre aussi longtemps que l'app.
            std::mem::forget(obj);
        }
    }
}
