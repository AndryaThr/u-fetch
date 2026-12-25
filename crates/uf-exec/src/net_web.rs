//! Le navigateur n'ouvre pas de connexion TCP : MQTT, gRPC et les autres
//! protocoles bruts passent par l'agent local (plan 67).

use tokio::io::{AsyncRead, AsyncWrite};
use uf_model::CoreError;

use crate::http::{ResolvedRequest, Timings};

pub(crate) trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

pub(crate) struct Connected {
    pub stream: Box<dyn Stream>,
    pub timings: Timings,
    pub remote_ip: Option<String>,
}

pub(crate) async fn connect(
    _request: &ResolvedRequest,
    _alpn: &[&[u8]],
) -> Result<Connected, CoreError> {
    Err(CoreError::new("browser-unsupported").arg("feature", "TCP"))
}
