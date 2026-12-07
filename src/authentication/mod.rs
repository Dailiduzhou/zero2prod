//! 身份认证与密码安全模块（Stage 08：Argon2id 凭据校验）。

mod password;

pub use password::{validate_credentials, AuthError, Credentials};
