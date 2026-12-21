use super::{friendly_network_error, friendly_register_network_error, AuthSession, LinerApi};
use serde_json::{json, Value};

fn registration(email: &str, password: &str, username: &str) -> Result<Value, String> {
    let email = email.trim();
    let username = username.trim().to_ascii_lowercase();
    let valid_email = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && !domain.contains('@')
            && domain
                .rsplit_once('.')
                .is_some_and(|(name, zone)| !name.is_empty() && !zone.is_empty())
    });
    if !valid_email || email.chars().any(char::is_whitespace) {
        return Err("Введите почту в формате name@example.com.".into());
    }
    if !(3..=24).contains(&username.len())
        || !username
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(
            "Имя пользователя должно содержать от 3 до 24 латинских букв, цифр или знаков _."
                .into(),
        );
    }
    // Match the Worker's JavaScript string length without trimming passwords.
    if password.encode_utf16().count() < 6 {
        return Err("Придумайте пароль длиной от 6 символов.".into());
    }
    Ok(json!({ "email": email, "username": username, "password": password }))
}

fn auth_error(status: u16, body: &[u8]) -> String {
    let error = serde_json::from_slice::<Value>(body).unwrap_or_default();
    match (status, error["code"].as_str().unwrap_or_default()) {
        (401, _) | (_, "INVALID_CREDENTIALS") => "Проверьте почту или имя пользователя и пароль. Если у вас нет аккаунта, нажмите «Регистрация».",
        (_, "EMAIL_TAKEN") => "Эта почта уже зарегистрирована. Нажмите «Войти».",
        (_, "USERNAME_TAKEN") => "Это имя пользователя занято. Выберите другое.",
        (_, "INVALID_EMAIL") => "Проверьте адрес электронной почты.",
        (_, "INVALID_PASSWORD") => "Пароль должен содержать не менее 6 символов.",
        (_, "INVALID_USERNAME") => "Для имени используйте 3–24 латинские буквы, цифры или знак _.",
        (409, _) => "Почта или имя уже заняты. Проверьте данные.",
        (429, _) => "Слишком много попыток. Попробуйте позже.",
        (400, _) => "Проверьте введённые данные.",
        (500..=599, _) => "Сервис Vasyan временно недоступен. Попробуйте повторить через несколько секунд.",
        _ => "Не удалось завершить запрос. Попробуйте ещё раз.",
    }.into()
}

fn parse_session(status: u16, body: &[u8]) -> Result<AuthSession, String> {
    if !(200..300).contains(&status) {
        return Err(auth_error(status, body));
    }
    serde_json::from_slice::<AuthSession>(body)
        .ok()
        .filter(|s| !s.access_token.is_empty() && !s.refresh_token.is_empty())
        .ok_or_else(|| "Сервер не вернул данные для входа. Попробуйте войти снова.".into())
}

impl LinerApi {
    pub async fn login(&self, email: String, password: String) -> Result<AuthSession, String> {
        let payload = json!({ "email": email.trim(), "password": password });
        let url = format!("{}/v1/auth/login", self.base_url());
        let response = self
            .send_resilient(|c| c.post(&url).json(&payload))
            .await
            .map_err(|e| friendly_network_error(&e))?;
        self.accept_session(response).await
    }

    pub async fn register(
        &self,
        email: String,
        password: String,
        username: String,
    ) -> Result<AuthSession, String> {
        let payload = registration(&email, &password, &username)?;
        let url = format!("{}/v1/auth/register", self.base_url());
        // A timeout may happen after the account was created. Never resubmit automatically
        // (only fall back from a dead local proxy before any bytes leave the device).
        let response = self
            .send_once_safe_proxy(|c| c.post(&url).json(&payload))
            .await
            .map_err(|e| friendly_register_network_error(&e))?;
        self.accept_session(response).await
    }

    async fn accept_session(&self, response: reqwest::Response) -> Result<AuthSession, String> {
        let status = response.status().as_u16();
        let body = response
            .bytes()
            .await
            .map_err(|_| {
                "Ответ от сервера прервался. Если аккаунт уже создан, попробуйте войти."
            })?;
        let session = parse_session(status, &body)?;
        *self.session.write().await = Some(session.clone());
        Self::save_session_async(Some(session.clone())).await;
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_preserves_password_and_normalizes_name() {
        let body = registration(" a@example.org ", " hello ", "  A_1 ").unwrap();
        assert_eq!(
            body,
            json!({"email":"a@example.org","username":"a_1","password":" hello "})
        );
        assert!(registration("name", "123456", "a_1").is_err());
        assert!(registration("a@b.c", "12345", "a_1").is_err());
        for name in ["xy", "друг", "new user", "abcdefghijklmnopqrstuvwxyz"] {
            assert!(registration("a@b.c", "123456", name).is_err());
        }
    }

    #[test]
    fn login_and_signup_accept_the_same_session() {
        let data = br#"{"accessToken":"access","refreshToken":"refresh","user":{"id":"a","username":"alice"}}"#;
        for status in [200, 201] {
            let session = parse_session(status, data).unwrap();
            assert_eq!(session.user.unwrap().username, "alice");
            assert_eq!(session.refresh_token, "refresh");
        }
        assert!(parse_session(201, br#"{"accessToken":"","refreshToken":"r"}"#).is_err());
        assert!(parse_session(200, b"not JSON").is_err());
    }

    #[test]
    fn show_only_actionable_errors() {
        let msg = parse_session(401, br#"{"message":"Invalid email or password.","code":"INVALID_CREDENTIALS","reqId":"internal"}"#).unwrap_err();
        assert!(msg.contains("Регистрация"));
        assert!(!msg.contains("internal") && !msg.contains("401") && !msg.contains("INVALID"));
        assert!(auth_error(409, br#"{"code":"EMAIL_TAKEN"}"#).contains("почта"));
        assert!(auth_error(409, br#"{"code":"USERNAME_TAKEN"}"#).contains("имя"));
        assert!(!auth_error(502, b"<html>details</html>").contains("details"));
    }
}
