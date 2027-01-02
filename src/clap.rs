//! Opens an instrument plugin in the open CLAP format and plays it, the way a music program does.
//! Only what Loba Cero needs: notes, settings and MIDI in, stereo out, and no window.

use clap_sys::{audio_buffer::*, entry::*, events::*, ext::log::*, ext::state::*, factory::plugin_factory::*, host::*, plugin::*, process::*, stream::*, version::*};
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The most frames asked for at once.
pub const BLOCK: usize = 64;

/// A plugin file that has been opened. It stays in memory until the program ends, because closing
/// one that has started threads of its own isn't safe.
pub struct Module {
    factory: *const clap_plugin_factory,
    id: CString,
}
// The factory may be used from any thread, and is never changed.
unsafe impl Send for Module {}
unsafe impl Sync for Module {}

impl Module {
    pub fn open(path: &Path, id: &str) -> Result<Module, String> {
        // The plugin finds its instruments from this.
        let text = std::path::absolute(path).map_err(|e| e.to_string())?.to_string_lossy().into_owned();
        let c = CString::new(text.clone()).map_err(|e| e.to_string())?;
        // SAFETY: the user installed this plugin and chose to play with it, as in any music program.
        unsafe {
            let lib = std::mem::ManuallyDrop::new(libloading::Library::new(&text).map_err(|e| e.to_string())?);
            let entry = *lib.get::<*const clap_plugin_entry>(b"clap_entry\0").map_err(|e| e.to_string())?;
            let entry = entry.as_ref().ok_or("it isn't a CLAP plugin")?;
            if !clap_version_is_compatible(entry.clap_version) || !entry.init.is_some_and(|f| f(c.as_ptr())) {
                return Err("it didn't start".into());
            }
            let factory = entry.get_factory.map_or(null(), |f| f(CLAP_PLUGIN_FACTORY_ID.as_ptr())).cast::<clap_plugin_factory>();
            if factory.is_null() {
                return Err("it has no instrument inside".into());
            }
            Ok(Module { factory, id: CString::new(id).map_err(|e| e.to_string())? })
        }
    }
}

/// What the plugin can ask of us.
struct Host {
    clap: clap_host,
    /// Problems it has told us about, such as recordings that aren't there.
    said: Mutex<Vec<String>>,
    /// It wants a moment outside the sound thread.
    call: AtomicBool,
}
unsafe fn host<'a>(h: *const clap_host) -> Option<&'a Host> {
    h.as_ref().and_then(|h| h.host_data.cast::<Host>().cast_const().as_ref())
}
unsafe extern "C" fn log(h: *const clap_host, level: clap_log_severity, text: *const c_char) {
    if let (Some(h), false) = (host(h), text.is_null() || level < CLAP_LOG_ERROR) {
        if let Ok(mut s) = h.said.lock() {
            s.push(CStr::from_ptr(text).to_string_lossy().into_owned());
        }
    }
}
static LOG: clap_host_log = clap_host_log { log: Some(log) };
unsafe extern "C" fn extension(_: *const clap_host, id: *const c_char) -> *const c_void {
    if !id.is_null() && CStr::from_ptr(id) == CLAP_EXT_LOG {
        return (&raw const LOG).cast();
    }
    null()
}
unsafe extern "C" fn nothing(_: *const clap_host) {}
unsafe extern "C" fn call(h: *const clap_host) {
    if let Some(h) = host(h) {
        h.call.store(true, Ordering::Relaxed);
    }
}

/// One thing that happens at the beginning of a block.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ev {
    On(u8, f32),
    Off(u8),
    /// Everything stops within a moment.
    Hush,
    Set(u32, f64),
    Midi([u8; 3]),
}
#[repr(C)]
#[derive(Clone, Copy)]
union Slot {
    head: clap_event_header,
    note: clap_event_note,
    set: clap_event_param_value,
    midi: clap_event_midi,
}
impl Slot {
    fn new(e: Ev) -> Slot {
        fn head<T>(type_: u16) -> clap_event_header {
            clap_event_header { size: std::mem::size_of::<T>() as u32, time: 0, space_id: CLAP_CORE_EVENT_SPACE_ID, type_, flags: 0 }
        }
        let note = |type_, key: i16, velocity| Slot { note: clap_event_note { header: head::<clap_event_note>(type_), note_id: -1, port_index: 0, channel: 0, key, velocity } };
        match e {
            Ev::On(k, v) => note(CLAP_EVENT_NOTE_ON, k as i16, v as f64),
            Ev::Off(k) => note(CLAP_EVENT_NOTE_OFF, k as i16, 0.0),
            Ev::Hush => note(CLAP_EVENT_NOTE_CHOKE, -1, 0.0),
            Ev::Set(param_id, value) => Slot { set: clap_event_param_value { header: head::<clap_event_param_value>(CLAP_EVENT_PARAM_VALUE), param_id, cookie: null_mut(), note_id: -1, port_index: -1, channel: -1, key: -1, value } },
            Ev::Midi(data) => Slot { midi: clap_event_midi { header: head::<clap_event_midi>(CLAP_EVENT_MIDI), port_index: 0, data } },
        }
    }
}
unsafe extern "C" fn size(l: *const clap_input_events) -> u32 {
    let slots = &*(*l).ctx.cast::<Vec<Slot>>();
    slots.len() as u32
}
unsafe extern "C" fn get(l: *const clap_input_events, i: u32) -> *const clap_event_header {
    let slots = &*(*l).ctx.cast::<Vec<Slot>>();
    slots.get(i as usize).map_or(null(), |s| (s as *const Slot).cast())
}
unsafe extern "C" fn push(_: *const clap_output_events, _: *const clap_event_header) -> bool {
    true
}
unsafe extern "C" fn read(s: *const clap_istream, to: *mut c_void, n: u64) -> i64 {
    let rest = &mut *(*s).ctx.cast::<&[u8]>();
    let n = rest.len().min(n as usize);
    std::ptr::copy_nonoverlapping(rest.as_ptr(), to.cast(), n);
    *rest = &rest[n..];
    n as i64
}

/// One copy of the instrument, ready to sound.
pub struct Plug {
    plugin: *const clap_plugin,
    host: Box<Host>,
    slots: Vec<Slot>,
    out: Box<[[f32; BLOCK]; 2]>,
    started: bool,
    time: i64,
    _module: Arc<Module>,
}
// One thread at a time has it: first the one that prepares it, then the one that plays it.
unsafe impl Send for Plug {}

impl Plug {
    /// Made with these saved settings. Takes as long as loading its recordings does.
    pub fn new(module: &Arc<Module>, state: &[u8], rate: f64) -> Result<Plug, String> {
        let mut host = Box::new(Host {
            clap: clap_host {
                clap_version: CLAP_VERSION,
                host_data: null_mut(),
                name: c"VillaWolf Music Notation".as_ptr(),
                vendor: c"VillaWolf".as_ptr(),
                url: c"".as_ptr(),
                version: c"1".as_ptr(),
                get_extension: Some(extension),
                request_restart: Some(nothing),
                request_process: Some(nothing),
                request_callback: Some(call),
            },
            said: Mutex::default(),
            call: AtomicBool::new(false),
        });
        host.clap.host_data = (&raw mut *host).cast();
        // SAFETY: called in the order the format asks for, on one thread; `host` stays where it is
        // until the plugin is gone.
        unsafe {
            let make = (*module.factory).create_plugin.ok_or("it can't be opened")?;
            let plugin = make(module.factory, &host.clap, module.id.as_ptr());
            let p = plugin.as_ref().ok_or("it is another instrument")?;
            let mut plug = Plug { plugin, host, slots: Vec::with_capacity(64), out: Box::new([[0.0; BLOCK]; 2]), started: false, time: 0, _module: module.clone() };
            if !p.init.is_some_and(|f| f(plugin)) {
                return Err("it didn't start".into());
            }
            let ext = p.get_extension.map_or(null(), |f| f(plugin, CLAP_EXT_STATE.as_ptr())).cast::<clap_plugin_state>();
            let load = ext.as_ref().and_then(|e| e.load).ok_or("it can't be told which instrument to be")?;
            let mut rest = state;
            let stream = clap_istream { ctx: (&raw mut rest).cast(), read: Some(read) };
            if !load(plugin, &stream) {
                return Err(plug.problem().unwrap_or("this version of Loba Cero is too old or too new".into()));
            }
            if !p.activate.is_some_and(|f| f(plugin, rate, 1, BLOCK as u32)) {
                return Err(plug.problem().unwrap_or("it didn't start".into()));
            }
            plug.started = true;
            if let Some(f) = p.start_processing {
                f(plugin);
            }
            match plug.problem() {
                Some(e) => Err(e),
                None => Ok(plug),
            }
        }
    }
    fn problem(&self) -> Option<String> {
        self.host.said.lock().ok()?.pop()
    }
    /// Up to `BLOCK` frames, after these events. False when it can't go on.
    pub fn run(&mut self, events: &[Ev], n: usize) -> bool {
        let n = n.min(BLOCK);
        self.slots.clear();
        self.slots.extend(events.iter().map(|e| Slot::new(*e)));
        let [l, r] = &mut *self.out;
        let mut sides = [l.as_mut_ptr(), r.as_mut_ptr()];
        let mut out = clap_audio_buffer { data32: sides.as_mut_ptr(), data64: null_mut(), channel_count: 2, latency: 0, constant_mask: 0 };
        let input = clap_input_events { ctx: (&raw mut self.slots).cast(), size: Some(size), get: Some(get) };
        let output = clap_output_events { ctx: null_mut(), try_push: Some(push) };
        let p = clap_process { steady_time: self.time, frames_count: n as u32, transport: null(), audio_inputs: null(), audio_outputs: &mut out, audio_inputs_count: 0, audio_outputs_count: 1, in_events: &input, out_events: &output };
        self.time += n as i64;
        // SAFETY: everything it is given lives until it returns.
        unsafe { (*self.plugin).process.is_some_and(|f| f(self.plugin, &p) != CLAP_PROCESS_ERROR) }
    }
    pub fn left(&self) -> &[f32; BLOCK] {
        &self.out[0]
    }
    pub fn right(&self) -> &[f32; BLOCK] {
        &self.out[1]
    }
}
impl Drop for Plug {
    fn drop(&mut self) {
        // SAFETY: nobody else has it any more.
        unsafe {
            let p = &*self.plugin;
            if self.started {
                if let Some(f) = p.stop_processing {
                    f(self.plugin);
                }
                if let Some(f) = p.deactivate {
                    f(self.plugin);
                }
            }
            if let (true, Some(f)) = (self.host.call.load(Ordering::Relaxed), p.on_main_thread) {
                f(self.plugin);
            }
            if let Some(f) = p.destroy {
                f(self.plugin);
            }
        }
    }
}
