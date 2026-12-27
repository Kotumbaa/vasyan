use super::VasyanApp;
use crate::{motion::Spring1D, runtime};
use gpui::Context;
use vasyan_core::{
    storage::AppSettings,
    updater::{self, Update, UpdateChannel},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub enum Status {
    Idle,
    Checking,
    Current,
    Available(Update),
    Downloading(u8),
    Installing,
    Error(String),
}

impl Status {
    pub fn installing(&self) -> bool {
        matches!(self, Self::Downloading(_) | Self::Installing)
    }
}

pub struct Updates {
    pub channel: UpdateChannel,
    pub dismissed_version: Option<String>,
    pub status: Status,
    pub spring: Spring1D,
    generation: u64,
}

impl Updates {
    pub fn new(settings: &AppSettings) -> Self {
        Self {
            channel: settings.update_channel,
            dismissed_version: settings.dismissed_version.clone(),
            status: Status::Idle,
            spring: Spring1D::critically_damped(0.0, 0.18),
            generation: 0,
        }
    }

    fn should_offer(&self, version: &str, manual: bool) -> bool {
        manual || self.dismissed_version.as_deref() != Some(version)
    }

    fn result(&mut self, result: Result<Option<Update>, String>, manual: bool) {
        self.status = match result {
            Ok(Some(update)) => {
                if self.should_offer(&update.version, manual) {
                    self.spring.set_target(1.0, false);
                }
                Status::Available(update)
            }
            Ok(None) => {
                if manual {
                    self.spring.set_target(1.0, false);
                }
                Status::Current
            }
            Err(error) => {
                if manual {
                    self.spring.set_target(1.0, false);
                }
                Status::Error(error)
            }
        };
    }
}

impl VasyanApp {
    pub fn select_update_channel(&mut self, channel: UpdateChannel, cx: &mut Context<Self>) {
        if channel == self.updates.channel || self.updates.status.installing() {
            return;
        }
        self.updates.channel = channel;
        self.save_settings();
        self.check_updates(true, cx);
    }

    pub fn check_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.updates.status.installing() {
            return;
        }
        if !manual && std::env::var_os("VASYAN_RESTORED").is_some() {
            self.updates.status =
                Status::Error("Восстановлена предыдущая версия. Можно повторить проверку.".into());
            self.updates.spring.set_target(1.0, self.reduced_motion);
            cx.notify();
            return;
        }
        let channel = self.updates.channel;
        self.updates.generation = self.updates.generation.wrapping_add(1);
        let generation = self.updates.generation;
        self.updates.status = Status::Checking;
        self.updates.spring.set_target(if manual { 1.0 } else { 0.0 }, self.reduced_motion);
        cx.notify();
        let http = self.api.http().clone();
        cx.spawn(async move |this, cx| {
            let result =
                runtime::run_tokio(async move { updater::check(&http, VERSION, channel).await })
                    .await;
            let _ = this.update(cx, |app, cx| {
                if app.updates.generation != generation {
                    return;
                }
                app.updates.result(result, manual);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn dismiss_update(&mut self, cx: &mut Context<Self>) {
        if self.updates.status.installing() {
            return;
        }
        if let Status::Available(update) = &self.updates.status {
            self.updates.dismissed_version = Some(update.version.clone());
            self.save_settings();
        }
        self.updates.spring.set_target(0.0, self.reduced_motion);
        cx.notify();
    }

    pub fn install_update(&mut self, cx: &mut Context<Self>) {
        let Status::Available(update) = &self.updates.status else {
            return;
        };
        if self.updates.spring.target == 0.0 {
            return;
        }
        let update = update.clone();
        let http = self.api.http().clone();
        self.updates.status = Status::Downloading(0);
        cx.notify();

        // At most one message per percentage point. Keep network, hashing,
        // decompression and the helper handshake off the window thread.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let task = runtime::tokio_runtime().spawn(async move {
            updater::fetch(&http, &update, |percent| {
                let _ = tx.send(percent);
            })
            .await
        });
        cx.spawn(async move |this, cx| {
            while let Some(percent) = rx.recv().await {
                if this
                    .update(cx, |app, cx| {
                        app.updates.status = Status::Downloading(percent);
                        cx.notify();
                    })
                    .is_err()
                {
                    task.abort();
                    return;
                }
            }
            let result = match task.await {
                Ok(Ok(exe)) => {
                    if this
                        .update(cx, |app, cx| {
                            app.updates.status = Status::Installing;
                            cx.notify();
                        })
                        .is_err()
                    {
                        return;
                    }
                    runtime::tokio_runtime()
                        .spawn_blocking(move || updater::prepare_restart(exe))
                        .await
                        .unwrap_or_else(|_| Err("Не удалось подготовить установку.".into()))
                }
                Ok(Err(message)) => Err(message),
                Err(_) => Err("Не удалось проверить пакет обновления.".into()),
            };
            let _ = this.update(cx, |app, cx| match result {
                Ok(()) => cx.quit(),
                Err(error) => {
                    app.updates.status = Status::Error(error);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_only_hides_the_same_version_on_startup() {
        let updates = Updates::new(&AppSettings {
            dismissed_version: Some("0.3.0".into()),
            ..Default::default()
        });
        assert!(!updates.should_offer("0.3.0", false));
        assert!(updates.should_offer("0.3.0", true));
        assert!(updates.should_offer("0.3.1", false));
    }

    #[test]
    fn automatic_failures_stay_in_settings() {
        let mut updates = Updates::new(&AppSettings::default());
        updates.result(Err("offline".into()), false);
        assert!(matches!(updates.status, Status::Error(_)));
        assert_eq!(updates.spring.target, 0.0);
        updates.result(Err("offline".into()), true);
        assert_eq!(updates.spring.target, 1.0);
    }
}
