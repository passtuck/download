macro_rules! bind {
    ($app:ident, $page:ident.$register:ident, || $body:expr) => {
        bind!(@ $app, $page.$register, [], $body)
    };
    ($app:ident, $page:ident.$register:ident, |$($arg:ident),*| $body:expr) => {
        bind!(@ $app, $page.$register, [$($arg),*], $body)
    };
    (@ $app:ident, $page:ident.$register:ident, [$($arg:ident),*], $body:expr) => {{
        let weak = $app.as_weak();
        $page.$register(move |$($arg),*| {
            if let Some($app) = weak.upgrade() {
                let $app = &$app;
                $body;
            }
        });
    }};
}

pub(crate) use bind;
