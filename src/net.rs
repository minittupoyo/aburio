use std::{future::Future, sync::OnceLock};

use futures::{FutureExt, future::BoxFuture};
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};

pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Runtime::new().expect("tokio runtime"))
}

/// tokio上で実行し、キャンセル時はタスクも中断する
pub async fn run<T: Send + 'static>(
    future: impl Future<Output = anyhow::Result<T>> + Send + 'static,
) -> anyhow::Result<T> {
    struct Abort(tokio::task::AbortHandle);
    impl Drop for Abort {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let handle = runtime().spawn(future);
    let _abort = Abort(handle.abort_handle());
    handle.await?
}

/// GPUIの画像読み込み用HTTPクライアント
pub struct Http(reqwest::Client);

impl Http {
    pub fn new() -> Self {
        Self(reqwest::Client::new())
    }
}

impl HttpClient for Http {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        req: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let client = self.0.clone();
        let uri = req.uri().to_string();
        let method = req.method().clone();
        let headers = req.headers().clone();
        run(async move {
            let res = client.request(method, uri).headers(headers).send().await?;
            let status = res.status();
            let bytes = res.bytes().await?;
            Ok(Response::builder()
                .status(status)
                .body(AsyncBody::from_bytes(bytes))?)
        })
        .boxed()
    }
}
