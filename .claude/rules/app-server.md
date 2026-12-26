---
paths:
  - "crates/stokesforge-app/src/app/server.rs"
  - "crates/stokesforge-app/src/app.rs"
  - "crates/stokesforge-app/src/app/detached_*.rs"
  - "crates/stokesforge-app/src/app/window_detach.rs"
  - "crates/stokesforge-app-state/src/state/autosave.rs"
---

## Application server thread: lock discipline

- Server thread lock discipline (#475): the thread of `app/server.rs` only `try_lock`s the shared `AppState`, does no heavy work under the lock (the autosave write and the commands of a finished import run with the lock released, on a scratch `AppState` over `with_new_identity()`, so a UI write meanwhile is refused with MacroOpen and never joins the Import entry; the autosave keeps the UI's own sender, it only reads), executes no other command and never drops a script engine; a finished script calls the waker (`AppState::set_waker`); `poll_autosave` / `poll_script` / `poll_recalc` are called only in `app/server.rs`; the windows are woken in one place (`wake()`, one `request_repaint_of`, only when something changed, focus plays no part) and `logic` schedules no wake; the lock covers the whole `StokesForgeApp` (step 2, L0): the thread locks it but touches only `.state`; `ui` never calls `show_viewport_deferred`, it queues the windows (`pending_viewports`) and `ServedApp::ui` publishes them with `publish_viewports` AFTER releasing the guard (guard `show_viewport_deferred_lives_only_in_the_publish_function`); a viewport closure locks only through `lock_app_from_viewport`, after the root released its guard (it panics instead of hanging if its thread holds the UI guard; guard `the_application_lock_is_taken_only_by_the_server_module`). Detached windows: `.claude/rules/windows.md`. Locked by `the_background_polls_and_the_wake_live_only_in_the_server_module`, `the_server_thread_never_blocks_on_the_lock` and the embed test of `server.rs`. Not seen: what is called under the lock in `server_tick` (no heavy work), the cost of the post-recalc `refresh` on a big project (L4).
