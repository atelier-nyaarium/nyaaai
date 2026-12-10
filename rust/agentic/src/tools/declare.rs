//! A tool's declaration, and a pack's table of tools.

use std::sync::Arc;

use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::{Object, Value, parse_json};
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::conversation::ToolListing;

use super::tool::{Declared, Invocation, Ran, Thrown, Tool};

////////////////////////////////
//  Interfaces & Types

#[derive(Debug, Clone, Copy, Default)]
pub struct Traits {
    pub read_only: bool,
    pub concurrent: bool,
    pub restores: bool,
}

/// One tool's run over its pack.
pub type Handler<P, C> =
    fn(Arc<P>, Value, Invocation<C>) -> BoxFuture<'static, Result<Ran, Thrown>>;

pub struct PackTool<P, C> {
    descriptor: Declared,
    pack: Arc<P>,
    handler: Handler<P, C>,
}

/// What a handler method answers.
pub trait Answer {
    fn answer(self) -> Result<Ran, Thrown>;
}

////////////////////////////////
//  Constants

pub const READER: Traits = Traits {
    read_only: true,
    concurrent: true,
    restores: false,
};

pub const RESTORED: Traits = Traits {
    read_only: true,
    concurrent: true,
    restores: true,
};

pub const WRITER: Traits = Traits {
    read_only: false,
    concurrent: false,
    restores: false,
};

////////////////////////////////
//  Functions & Helpers

impl Answer for Ran {
    fn answer(self) -> Result<Ran, Thrown> {
        Ok(self)
    }
}

impl Answer for Result<Ran, Thrown> {
    fn answer(self) -> Result<Ran, Thrown> {
        self
    }
}

pub fn schema(text: &str) -> Object {
    match parse_json(text) {
        Some(Value::Object(object)) => object,
        _ => panic!("a listing schema is a JSON object"),
    }
}

pub fn declared(
    name: &str,
    description: &str,
    input: &str,
    output: &str,
    traits: Traits,
) -> Declared {
    Declared {
        listing: ToolListing {
            name: name.to_owned(),
            description: description.to_owned(),
            input_schema: schema(input),
            concurrent: traits.concurrent.then_some(()),
            parks: None,
            restores: traits.restores.then_some(()),
            pinned: None,
            searches: None,
            reloads: None,
        },
        output_schema: schema(output),
        read_only: traits.read_only.then_some(()),
        slots: None,
    }
}

pub fn decoded<T: Shape>(input: &Value) -> Result<T, Thrown> {
    T::decode(input).map_err(|refusal| refusal.to_string().into())
}

impl<P, C> Tool<C> for PackTool<P, C>
where
    P: Send + Sync + 'static,
    C: Clone + Send + Sync + 'static,
{
    fn descriptor(&self) -> &Declared {
        &self.descriptor
    }

    fn run(&self, input: Value, call: Invocation<C>) -> BoxFuture<'static, Result<Ran, Thrown>> {
        (self.handler)(Arc::clone(&self.pack), input, call)
    }
}

/// One tool a row, in row order.
pub fn pack_tools<P, C>(pack: Arc<P>, rows: Vec<(Declared, Handler<P, C>)>) -> Vec<Arc<dyn Tool<C>>>
where
    P: Send + Sync + 'static,
    C: Clone + Send + Sync + 'static,
{
    rows.into_iter()
        .map(|(descriptor, handler)| {
            let tool = PackTool {
                descriptor,
                pack: Arc::clone(&pack),
                handler,
            };
            Arc::new(tool) as Arc<dyn Tool<C>>
        })
        .collect()
}

/// A handler that decodes its input, then calls a pack method.
macro_rules! tool_handler {
    ($method:ident, $input:ty) => {
        |pack, input, call| {
            Box::pin(async move {
                let input = $crate::tools::declare::decoded::<$input>(&input)?;
                $crate::tools::declare::Answer::answer(pack.$method(input, &call).await)
            })
        }
    };
}

/// A pack's tools, one row a tool; a row's name is its module in `listings`.
macro_rules! pack_table {
    (
        $(#[$meta:meta])*
        $vis:vis struct $table:ident;
        static $descriptors:ident;
        fn $tools:ident($pack:ident);
        listings $listings:ident;
        $($name:ident => $method:ident($input:ty), $description:expr, $traits:expr;)+
    ) => {
        $(#[$meta])*
        $vis struct $table {
            $(pub $name: $crate::tools::tool::Declared,)+
        }

        $vis static $descriptors: std::sync::LazyLock<$table> = std::sync::LazyLock::new(|| $table {
            $($name: $crate::tools::declare::declared(
                stringify!($name),
                $description,
                $listings::$name::INPUT,
                $listings::$name::OUTPUT,
                $traits,
            ),)+
        });

        fn $tools<C: Clone + Send + Sync + 'static>(
            pack: std::sync::Arc<$pack<C>>,
        ) -> Vec<std::sync::Arc<dyn $crate::tools::tool::Tool<C>>> {
            let descriptors = &*$descriptors;
            let rows = vec![$({
                let handler: $crate::tools::declare::Handler<$pack<C>, C> =
                    $crate::tools::declare::tool_handler!($method, $input);
                (descriptors.$name.clone(), handler)
            },)+];
            $crate::tools::declare::pack_tools(pack, rows)
        }
    };
}

pub(crate) use pack_table;
pub(crate) use tool_handler;
