use super::VasyanApp;
use crate::runtime;
use gpui::Context;
use std::time::{Duration, Instant};
use vasyan_core::lan_connect::{
    now_millis, LanCommandAction, LanCommandPayload, LanConnectEvent, LanPlaybackStatePayload,
    LanRemoteCommand, LanRemoteState, LanTrackPayload, LOCAL_CLAIM_GRACE_MS,
};
use vasyan_core::models::Track;

pub(super) struct PendingHandoff {
    id: String,
    peer: String,
    track: String,
    sent: Instant,
}

impl VasyanApp {
    pub(super) fn claim_local_slave(&mut self) {
        self.lan_is_local_slave = true;
        self.lan_last_local_claim_at = Some(Instant::now());
    }

    pub fn push_lan_state(&mut self, force: bool) {
        let track_payload = self.current_track().map(LanTrackPayload::from);
        let track_id = track_payload.as_ref().map(|t| t.id.clone());
        let is_playing = self.is_playing || self.is_buffering;
        let duration_ms = if self.duration_ms > 0 {
            self.duration_ms
        } else {
            track_payload.as_ref().map(|t| t.duration_ms).unwrap_or(0)
        };
        let vol_pct = (self.volume.clamp(0.0, 1.0) * 100.0).round() as u32;
        let pos_ms = self.position_ms;
        let sig = (
            track_id,
            is_playing,
            self.lan_is_local_slave,
            duration_ms,
            vol_pct,
        );

        let sig_changed = self.lan_last_sent_sig.as_ref() != Some(&sig);
        let pos_jumped = pos_ms.abs_diff(self.lan_last_sent_pos_ms) >= 1500;
        let periodic_due =
            is_playing && self.lan_last_sent_at.elapsed() >= Duration::from_millis(1000);

        if !(force || sig_changed || pos_jumped || periodic_due) {
            return;
        }

        self.lan_last_sent_sig = Some(sig);
        self.lan_last_sent_pos_ms = pos_ms;
        self.lan_last_sent_at = Instant::now();

        let payload = LanPlaybackStatePayload {
            // Ordinary state includes buffering. Only acknowledge after startup and seek.
            handoff_id: if self.is_playing && !self.is_buffering && self.lan_pending_seek.is_none() {
                self.lan_incoming.take()
            } else { None },
            is_playing,
            position_ms: pos_ms,
            duration_ms,
            volume: Some(self.volume.clamp(0.0, 1.0)),
            is_slave: Some(self.lan_is_local_slave),
            updated_at: now_millis(),
            track: track_payload,
        };
        self.lan.send_desktop_state(payload);
    }

    pub(super) fn start_lan_listener(
        &self,
        mut rx: tokio::sync::mpsc::UnboundedReceiver<LanConnectEvent>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            loop {
                let (ev_opt, next_rx) = runtime::run_tokio(async move {
                    let ev = rx.recv().await;
                    (ev, rx)
                })
                .await;
                rx = next_rx;
                let Some(ev) = ev_opt else {
                    break;
                };

                let keep_going = this.update(cx, |app, cx| match ev {
                    LanConnectEvent::PeersChanged(peers) => {
                        app.lan_peers = peers;
                        app.push_lan_state(true);
                        cx.notify();
                    }
                    LanConnectEvent::RemoteState(remote) => {
                        let confirmed = app.lan_outgoing.as_ref().is_some_and(|pending| {
                            pending.sent.elapsed() < Duration::from_secs(30)
                                && pending.peer == remote.device_id && remote.is_playing
                                && remote.handoff_id.as_ref() == Some(&pending.id)
                                && remote.track.as_ref().is_some_and(|t| t.id == pending.track)
                                && app.current_track().is_some_and(|t| t.id == pending.track)
                        });
                        if confirmed {
                            app.lan_outgoing = None;
                            app.lan_is_local_slave = false;
                            app.pause_at_current_position();
                            app.set_playback_state(false, false);
                        }
                        let local_active = app.is_playing || app.is_buffering;
                        let grace_elapsed = app
                            .lan_last_local_claim_at
                            .map(|t| t.elapsed() > Duration::from_millis(LOCAL_CLAIM_GRACE_MS))
                            .unwrap_or(true);
                        if remote.is_playing && !local_active && grace_elapsed {
                            app.lan_is_local_slave = false;
                        }
                        app.lan_remote_states
                            .insert(remote.device_id.clone(), remote);
                        app.push_lan_state(false);
                        cx.notify();
                    }
                    LanConnectEvent::RemoteStateCleared { device_id } => {
                        if app.lan_outgoing.as_ref().is_some_and(|h| h.peer == device_id) {
                            app.lan_outgoing = None;
                        }
                        app.lan_remote_states.remove(&device_id);
                        cx.notify();
                    }
                    LanConnectEvent::Command(cmd) => {
                        app.handle_lan_command(cmd, cx);
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn play_lan_track(
        &mut self,
        track_payload: LanTrackPayload,
        position_ms: Option<u64>,
        queue: Option<Vec<LanTrackPayload>>,
        start_index: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.claim_local_slave();
        let target_id = track_payload.id.clone();
        let mut tracks: Vec<Track> = queue
            .filter(|q| !q.is_empty())
            .map(|q| q.into_iter().map(LanTrackPayload::into_track).collect())
            .unwrap_or_else(|| vec![track_payload.into_track()]);

        if tracks.is_empty() {
            return;
        }
        let target_idx = start_index
            .filter(|&i| i < tracks.len())
            .or_else(|| tracks.iter().position(|t| t.id == target_id))
            .unwrap_or(0);

        self.cancel_wave();
        self.is_shuffled = false;
        self.playback_core.set_queue(tracks.clone(), target_idx);
        self.original_queue = tracks.clone();
        self.queue = std::mem::take(&mut tracks);
        self.play_index(target_idx, cx);
        if let Some(pos) = position_ms.filter(|&ms| ms > 0) {
            self.lan_pending_seek = Some((self.audio.current_epoch(), pos));
        }
    }

    pub(super) fn handle_lan_command(&mut self, cmd: LanRemoteCommand, cx: &mut Context<Self>) {
        match cmd.action {
            LanCommandAction::Play => {
                if let Some(track) = cmd.track {
                    self.play_lan_track(track, cmd.position_ms, cmd.queue, cmd.start_index, cx);
                    self.lan_incoming = cmd.handoff_id;
                } else {
                    self.claim_local_slave();
                    if !self.is_playing && self.current_track().is_some() {
                        self.audio.resume();
                        self.set_playback_state(true, self.is_buffering);
                    }
                }
            }
            LanCommandAction::Pause => {
                self.wave_ended_at = None;
                if self.is_playing {
                    self.pause_at_current_position();
                }
            }
            LanCommandAction::Toggle => {
                self.toggle_play_pause(cx);
                return;
            }
            LanCommandAction::Next => {
                self.claim_local_slave();
                self.next_track(cx);
            }
            LanCommandAction::Prev => {
                self.claim_local_slave();
                self.prev_track(cx);
            }
            LanCommandAction::Seek => {
                if let Some(pos) = cmd.position_ms {
                    self.seek_to(pos, cx);
                    return;
                }
            }
            LanCommandAction::RequestHandoff => {
                let Some(i) = self.current_index else { return };
                let Some(song) = self.queue.get(i) else { return };
                if song.id.starts_with("file:") { return; }
                let playable = |t: &&Track| !t.id.starts_with("file:");
                let before = self.queue[..i].iter().filter(playable).count();
                let tracks: Vec<_> = self.queue.iter().filter(playable).collect();
                let offset = before.min(tracks.len().saturating_sub(500));
                let queue = tracks.into_iter().skip(offset).take(500).map(LanTrackPayload::from).collect();
                let wait = self.is_playing && self.lan_remote_states.get(&cmd.from_device_id)
                    .is_some_and(|p| p.supports_handoff_ack);
                let handoff_id = wait.then(|| format!("{}-{}", now_millis(), self.audio.current_epoch()));
                let pending = handoff_id.as_ref().map(|id| PendingHandoff {
                    id: id.clone(), peer: cmd.from_device_id.clone(), track: song.id.clone(), sent: Instant::now(),
                });
                self.lan.send_command(LanCommandPayload {
                    action: LanCommandAction::Handoff,
                    position_ms: Some(self.position_ms),
                    volume: None,
                    track: Some(LanTrackPayload::from(song)),
                    queue: Some(queue),
                    start_index: Some(before - offset),
                    handoff_id,
                    shuffle: None,
                    target_device_id: Some(cmd.from_device_id),
                });
                self.lan_outgoing = pending;
                if wait { return; }
                self.lan_is_local_slave = false;
                self.lan_pending_seek = None;
                if self.is_playing || self.is_buffering {
                    self.pause_at_current_position();
                    self.set_playback_state(false, false);
                }
            }
            LanCommandAction::Handoff => {
                if let Some(track) = cmd.track {
                    self.play_lan_track(track, cmd.position_ms, cmd.queue, cmd.start_index, cx);
                    self.lan_incoming = cmd.handoff_id;
                } else {
                    self.lan_is_local_slave = false;
                    self.lan_pending_seek = None;
                    if self.is_playing || self.is_buffering {
                        self.pause_at_current_position();
                        self.set_playback_state(false, false);
                    }
                }
            }
            LanCommandAction::SetVolume => {
                if let Some(v) = cmd.volume {
                    self.set_volume_live(v, cx);
                    return;
                }
            }
        }
        self.push_lan_state(true);
        cx.notify();
    }

    pub fn active_lan_remote(&self) -> Option<LanRemoteState> {
        if self.lan_is_local_slave {
            return None;
        }
        let mut list: Vec<LanRemoteState> = self
            .lan_remote_states
            .values()
            .filter(|s| s.track.is_some())
            .cloned()
            .collect();
        if list.is_empty() {
            return None;
        }
        list.sort_by(|a, b| {
            b.is_slave
                .unwrap_or(false)
                .cmp(&a.is_slave.unwrap_or(false))
                .then_with(|| b.is_playing.cmp(&a.is_playing))
                .then_with(|| b.updated_at.cmp(&a.updated_at))
        });
        let best = list.into_iter().next()?;
        let desktop_playing = self.is_playing || self.is_buffering;
        if !best.is_slave.unwrap_or(false) && !best.is_playing && desktop_playing {
            return None;
        }
        Some(best)
    }

    pub fn send_lan_command(&self, action: LanCommandAction, target_device_id: String) {
        self.lan.send_command(LanCommandPayload {
            action,
            handoff_id: None,
            position_ms: None,
            volume: None,
            track: None,
            queue: None,
            start_index: None,
            shuffle: None,
            target_device_id: Some(target_device_id),
        });
    }

    pub fn handoff_lan_to_desktop(&mut self, remote: LanRemoteState, cx: &mut Context<Self>) {
        if remote.supports_queue_handoff {
            self.send_lan_command(LanCommandAction::RequestHandoff, remote.device_id);
            return;
        }
        self.claim_local_slave();
        let target_id = remote.device_id.clone();
        if let Some(entry) = self.lan_remote_states.get_mut(&target_id) {
            entry.is_playing = false;
            entry.is_slave = Some(false);
        }
        self.lan.send_command(LanCommandPayload {
            action: LanCommandAction::Handoff,
            handoff_id: None,
            position_ms: None,
            volume: None,
            track: None,
            queue: None,
            start_index: None,
            shuffle: None,
            target_device_id: Some(target_id),
        });
        if let Some(track) = remote.track {
            let pos = (remote.position_ms > 0).then_some(remote.position_ms);
            self.play_lan_track(track, pos, None, None, cx);
        }
        self.push_lan_state(true);
        cx.notify();
    }

}
