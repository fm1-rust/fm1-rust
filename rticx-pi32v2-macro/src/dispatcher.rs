//! Harden the receiver and installer emitted by rticx-async-pass 0.2.1.
//! Its dispatcher and idle executor otherwise have safe unit constructors.
use proc_macro2::Ident;
use quote::{format_ident, quote};
use rticx_async_pass::analyze::SubAnalysis;
use rticx_sw_pass::common::codegen::{
    dispatcher_ident, ident_uppercase, priority_ty_ident, sw_task_inputs_ident,
};
use std::collections::{HashMap, HashSet};
use syn::{Expr, Fields, Item, ItemMod, Type, ext::IdentExt, parse_quote, visit_mut::VisitMut};

pub(super) fn binding_ident(task: &Ident) -> Ident {
    format_ident!("__rticx_internal__{task}__BINDING")
}

fn wake_ident(task: &Ident) -> Ident {
    format_ident!("__rticx_internal__{task}__wake")
}

pub(super) fn protect(module: &mut ItemMod, model: &SubAnalysis) -> syn::Result<()> {
    let Some((_, items)) = &mut module.content else {
        return Err(syn::Error::new(
            module.ident.span(),
            "missing RTICX application body",
        ));
    };
    let mut dispatchers = HashSet::new();
    // Use the async pass's analyzed groups for every part of a binding,
    // including the idle tasks. Preserve the upstream queue drain order.
    let mut groups = model.tasks_priority_map.clone();
    if !model.prio_0_tasks.is_empty() {
        groups.insert(0, model.prio_0_tasks.clone());
    }
    for (&priority, tasks) in &groups {
        let dispatcher = if priority == 0 {
            format_ident!("__RticxAsyncPrio0ExecutorCore0")
        } else {
            dispatcher_ident(priority, 0)
        };
        let mut saw_receiver = false;
        let mut saw_dispatch = false;
        let task_trait = if priority == 0 {
            "RticIdleTask"
        } else {
            "RticTask"
        };
        for item in &mut *items {
            match item {
                Item::Struct(s) if s.ident.unraw() == dispatcher => {
                    if saw_receiver {
                        return Err(ambiguous(&s.ident));
                    }
                    if !matches!(s.fields, Fields::Unit) {
                        return Err(syn::Error::new_spanned(
                            &s.fields,
                            "expected a unit dispatcher",
                        ));
                    }
                    s.fields =
                        Fields::Named(parse_quote!({ _dispatch: self::__rticx_dispatch::Token }));
                    s.semi_token = None;
                    saw_receiver = true;
                }
                Item::Impl(i)
                    if matches!(i.self_ty.as_ref(), Type::Path(ty) if ty.path.is_ident(&dispatcher))
                        && i.trait_
                            .as_ref()
                            .is_some_and(|(_, path, _)| path.is_ident(task_trait)) =>
                {
                    if saw_dispatch {
                        return Err(ambiguous(&dispatcher));
                    }
                    let (_, path, _) = i.trait_.as_mut().expect("matched dispatcher trait");
                    *path = parse_quote!(self::rticx_traits::#path);
                    let mut polls = Polls(
                        tasks
                            .iter()
                            .map(|(t, _, _)| (wake_ident(t), binding_ident(t)))
                            .collect(),
                    );
                    polls.visit_item_impl_mut(i);
                    if !polls.0.is_empty() {
                        return Err(syn::Error::new(
                            dispatcher.span(),
                            "missing RTICX task poll",
                        ));
                    }
                    saw_dispatch = true;
                }
                _ => {}
            }
        }
        if !(saw_receiver && saw_dispatch) {
            return Err(syn::Error::new(
                module.ident.span(),
                format!("unexpected RTICX dispatcher for priority {priority}"),
            ));
        }
        dispatchers.insert(dispatcher);
    }
    if !dispatchers.is_empty() {
        // The application can re-export the runtime under its expected crate name.
        // Define the token here so such a facade cannot substitute a public constructor.
        items.push(parse_quote! {
            mod __rticx_dispatch {
                pub(super) struct Token(());

                /// # Safety
                /// Issue once per dispatcher, exclusively to its IRQ or idle context.
                pub(super) const unsafe fn startup_token() -> Token {
                    Token(())
                }
            }
        });
    }
    // The app macro runs before cfg removes nested items. Index all definitions
    // before taking any of the ones on which the generated unsafe code relies.
    let mut functions = HashMap::new();
    let mut statics = HashMap::new();
    for item in items {
        match item {
            Item::Fn(f) => record(&mut functions, f.sig.ident.unraw(), f),
            Item::Static(s) => record(&mut statics, s.ident.unraw(), s),
            Item::Mod(checks) if checks.ident == "__rticx_trait_checks" => {
                if let Some((_, body)) = &mut checks.content {
                    // Explicit imports take precedence over the core pass's `use super::*`.
                    body.push(parse_quote! {
                        #[allow(unused_imports)]
                        use super::rticx_traits::{RticIdleTask, RticTask};
                    });
                }
            }
            _ => {}
        }
    }
    let mut startup_tasks = Vec::new();
    for (priority, tasks) in groups {
        let group = priority_ty_ident(priority, 0);
        let name = format_ident!("__rticx_internal__{group}__try_install");
        let f = required(&mut functions, &name)?;
        f.sig.unsafety = Some(parse_quote!(unsafe));
        f.attrs.push(parse_quote! {
            #[doc = "# Safety\nThe owning dispatcher must serialize calls after the task \
                     and its slot are initialized. The selected task must have a queued input."]
        });
        let mut arms = Vec::new();
        for (task, _, _) in tasks {
            let binding = binding_ident(&task);
            let wake = wake_ident(&task);
            let slot = required(
                &mut statics,
                &format_ident!("__rticx_internal__{task}__PTR"),
            )?;
            slot.ident = binding.clone();
            slot.ty = parse_quote!(__rticx_backend::executor::Binding<#task, <#task as self::RticAsyncTask>::SpawnInput>);
            slot.expr = parse_quote!(__rticx_backend::executor::Binding::new(self::#wake));

            // Wakers set their own pending bit. Only interrupt dispatchers
            // need an extra notification. The idle loop already polls.
            let callback = required(&mut functions, &wake)?;
            callback.block = if priority == 0 {
                parse_quote!({})
            } else {
                let irq = &model.dispatcher_priority_map[&priority];
                parse_quote!({ __rticx_backend::export::pend(__rticx_backend::Interrupt::#irq); })
            };

            let storage = ident_uppercase(&task);
            let inputs = sw_task_inputs_ident(&task);
            arms.push(quote! {
                #group::#task => unsafe {
                    __rticx_backend::executor::Binding::try_start(&self::#binding, || {
                        let input = __rticx_backend::export::Queue::take_input(&self::#inputs);
                        (__rticx_backend::export::TaskStorage::assume_init_mut(&mut self::#storage), input)
                    })
                }
            });
            startup_tasks.push(task);
        }
        f.block = parse_quote!({ match task { #(#arms),* } });
    }
    let entry = required(&mut functions, &format_ident!("main"))?;
    let Some(attr) = entry.attrs.iter_mut().find(|a| {
        a.path()
            .segments
            .last()
            .is_some_and(|s| s.ident == "__entry")
    }) else {
        return Err(syn::Error::new(
            entry.sig.ident.span(),
            "missing RTICX startup attribute",
        ));
    };
    *attr = parse_quote!(#[__rticx_backend::__entry(#(#startup_tasks),*)]);
    let mut startup = Startup {
        dispatchers: &dispatchers,
        storage: HashSet::new(),
    };
    startup.visit_block_mut(&mut entry.block);

    // Bind only statics initialized by generated startup. Keep application
    // type names in task fields and hand-written code in their original scope.
    for name in startup.storage {
        let slot = required(&mut statics, &name)?;
        let Type::Path(ty) = slot.ty.as_mut() else {
            return Err(syn::Error::new_spanned(
                &slot.ty,
                "unexpected RTICX storage type",
            ));
        };
        let args = &ty.path.segments.last().expect("type path").arguments;
        ty.path = parse_quote!(__rticx_backend::export::TaskStorage #args);
        slot.expr = parse_quote!(__rticx_backend::export::TaskStorage::uninit());
    }
    Ok(())
}

// None marks a duplicate. Only a name requested by code generation needs
// to be unique; ordinary application items may have cfg-selected alternatives.
fn record<T>(items: &mut HashMap<Ident, Option<T>>, name: Ident, item: T) {
    items
        .entry(name)
        .and_modify(|value| *value = None)
        .or_insert(Some(item));
}

fn required<T>(items: &mut HashMap<Ident, Option<T>>, name: &Ident) -> syn::Result<T> {
    match items.remove(&name.unraw()) {
        Some(Some(item)) => Ok(item),
        Some(None) => Err(ambiguous(name)),
        None => Err(syn::Error::new(
            name.span(),
            format!("missing generated RTICX item `{name}`"),
        )),
    }
}

fn ambiguous(name: &Ident) -> syn::Error {
    syn::Error::new(
        name.span(),
        format!("ambiguous generated RTICX item `{name}`"),
    )
}

struct Startup<'a> {
    dispatchers: &'a HashSet<Ident>,
    storage: HashSet<Ident>,
}

impl VisitMut for Startup<'_> {
    // Nested functions (including the user's post_init) are outside startup.
    fn visit_item_mut(&mut self, _: &mut Item) {}
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        if let Expr::MethodCall(call) = expr {
            if call.method == "write"
                && let Expr::Path(receiver) = call.receiver.as_ref()
                && let Some(slot) = receiver.path.get_ident()
                && call.args.len() == 1
                && let Some(value) = call.args.first_mut()
            {
                self.storage.insert(slot.clone());
                if let Expr::Path(path) = &*value
                    && let Some(ty) = path.path.get_ident()
                    && self.dispatchers.contains(ty)
                {
                    // Startup constructs each dispatcher exactly once.
                    *value = parse_quote!(#ty { _dispatch: unsafe { self::__rticx_dispatch::startup_token() } });
                }
                *expr =
                    parse_quote!(__rticx_backend::export::TaskStorage::write(&mut #slot, #value));
                return;
            }
            if call.method == "exec"
                && call.args.is_empty()
                && let Expr::MethodCall(receiver) = call.receiver.as_ref()
                && receiver.method == "assume_init_mut"
            {
                let slot = &receiver.receiver;
                *expr = parse_quote! {
                    self::rticx_traits::RticIdleTask::exec(
                        __rticx_backend::export::TaskStorage::assume_init_mut(&mut #slot)
                    )
                };
                return;
            }
        }
        syn::visit_mut::visit_expr_mut(self, expr);
    }
}

// Replace just the per-task poll blocks in the pinned async pass. Keep
// scheduling, overflow handling, and re-pending in the upstream dispatcher.
struct Polls(HashMap<Ident, Ident>);
impl VisitMut for Polls {
    fn visit_expr_mut(&mut self, expr: &mut Expr) {
        if let Expr::Block(block) = expr
            && let [
                syn::Stmt::Local(_),
                syn::Stmt::Expr(Expr::MethodCall(call), _),
            ] = block.block.stmts.as_slice()
            && call.method == "poll"
            && let Some(Expr::Path(wake)) = call.args.first()
            && let Some(binding) = wake.path.get_ident().and_then(|w| self.0.remove(w))
        {
            *expr =
                parse_quote!(unsafe { __rticx_backend::executor::Binding::poll(&self::#binding) });
            return;
        }
        syn::visit_mut::visit_expr_mut(self, expr);
    }
}
