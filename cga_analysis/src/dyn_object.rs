use rustc_infer::{
    infer::TyCtxtInferExt,
    traits::{Obligation, ObligationCause},
};
use rustc_log::tracing::*;
use rustc_middle::ty::{GenericArgs, Instance, TraitRef, TyCtxt, TypingEnv};
use rustc_trait_selection::traits::query::evaluate_obligation::InferCtxtExt;
use rustc_type_ir::TypeVisitableExt;

pub(crate) fn dyn_object_call_to_impl_methods<'tcx>(
    virtual_instance: Instance<'tcx>,
    ty_env: TypingEnv<'tcx>,
    tcx: TyCtxt<'tcx>,
) -> Vec<Instance<'tcx>> {
    let trait_def_id = tcx.parent(virtual_instance.def_id());

    // When a dyn object vtable call is made, assume all impls of that trait are called.
    let trait_impls = tcx.trait_impls_of(trait_def_id);
    trait_impls
        .blanket_impls()
        .iter()
        .chain(trait_impls.non_blanket_impls().values().flatten())
        .filter_map(|impl_def_id| {
            let Ok(impl_trait) =
                tcx.try_normalize_erasing_regions(ty_env, tcx.impl_trait_ref(*impl_def_id).instantiate_identity())
            else {
                info!("Failed to normalize {impl_def_id:?}");
                return None;
            };
            let impl_trait_ty = impl_trait.self_ty();

            // Filter out uninstantiated impls with generic parameters.
            // TODO Unclear why we encounter these in monomorphized code, probably a bug somewhere.
            if impl_trait_ty.has_non_region_infer() || impl_trait_ty.has_non_region_param() {
                return None;
            }

            let impl_args = GenericArgs::identity_for_item(tcx, *impl_def_id);

            // Get the type for thing having an impl for the trait.
            let self_ty = tcx.type_of(*impl_def_id).instantiate(tcx, impl_args).skip_norm_wip();

            // Replace dyn binder Self with a concrete Self of the type of self_ty.
            // Without this replacement a &dyn would be passed to the function, but it expects &self.
            let trait_args =
                tcx.mk_args_from_iter(std::iter::once(self_ty.into()).chain(virtual_instance.args.iter().skip(1)));

            // Filter out impls that definitely do not implement our concrete trait type (given our concrete instance arguments).
            if !trait_ref_applies(TraitRef::from_assoc(tcx, trait_def_id, trait_args), ty_env, tcx).optimistic() {
                return None;
            }

            match Instance::try_resolve(tcx, ty_env, virtual_instance.def_id(), trait_args) {
                Ok(Some(instance)) => Some(instance),
                Ok(None) => {
                    warn!("Failed to resolve dyn vtable call {virtual_instance:#?} for {impl_def_id:#?} with {trait_args:#?}");
                    None
                }
                Err(err) => err.raise_fatal(),
            }
        })
        .collect()
}

enum Applicability {
    Applies,
    DoesNotApply,
    Ambiguous,
}

impl Applicability {
    pub fn optimistic(&self) -> bool {
        !matches!(self, Applicability::DoesNotApply)
    }
}

/// Check if a [TraitRef] applies given the current [TypingEnv].
fn trait_ref_applies<'tcx>(trait_ref: TraitRef<'tcx>, ty_env: TypingEnv<'tcx>, tcx: TyCtxt<'tcx>) -> Applicability {
    let (infcx, param_env) = tcx.infer_ctxt().build_with_typing_env(ty_env);
    let obligation = Obligation::new(tcx, ObligationCause::dummy(), param_env, trait_ref);
    let result = infcx.evaluate_obligation_no_overflow(&obligation);

    if result.must_apply_modulo_regions() {
        Applicability::Applies
    } else if result.may_apply() {
        Applicability::Ambiguous
    } else {
        Applicability::DoesNotApply
    }
}
