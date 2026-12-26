mod an_identity_kept_on_a_formal;
mod global_identities;
mod identity_fold_chains;
mod identity_fold_operands;
mod identity_folds;
mod instance_identities;
mod kept_dint_identities;
mod kept_identity;
mod logic_identities;
mod passed_identities;
mod shifted_dword_identities;
mod spilled_identities;
mod word_identity_stores;
mod zero_identities;

pub(in crate::tests) use an_identity_kept_on_a_formal::{
    AN_IDENTITY_KEPT_ON_A_FORMAL, AN_IDENTITY_KEPT_ON_A_FORMAL_CALLEES,
    AN_IDENTITY_KEPT_ON_A_FORMAL_DBS,
};
pub(in crate::tests) use global_identities::*;
pub(in crate::tests) use identity_fold_chains::*;
pub(in crate::tests) use identity_fold_operands::*;
pub(in crate::tests) use identity_folds::*;
pub(in crate::tests) use instance_identities::*;
pub(in crate::tests) use kept_dint_identities::*;
pub(in crate::tests) use kept_identity::*;
pub(in crate::tests) use logic_identities::*;
pub(in crate::tests) use passed_identities::*;
pub(in crate::tests) use shifted_dword_identities::*;
pub(in crate::tests) use spilled_identities::*;
pub(in crate::tests) use word_identity_stores::*;
pub(in crate::tests) use zero_identities::*;
