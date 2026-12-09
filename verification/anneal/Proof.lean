module
prelude
public import Expected
import Anneal.MirWp

namespace Proof

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp

private theorem execution (left right : Bool) :
    execProg (entryProgForBody Captured.program 0) 16 (Spec.query left right)
      (fun result => result = Spec.outcome left right) := by
  cases left <;> cases right <;> rfl

private theorem totalCorrectness : Spec.requirement Captured.program := by
  intro left right
  have ⟨post, terminates, out, returned, result⟩ :=
    wellFormed_and_spec_of_wp (entryProgForBody Captured.program 0)
      (Spec.query left right) 16 (fun result => result = Spec.outcome left right)
      (wpProg_of_execProg (execution left right))
  exact ⟨post, terminates, result ▸ returned⟩

private theorem val_bool (v : Val) (valid : checkVal v .bool = true) :
    ∃ b : Bool, v = .bool b := by
  cases v with
  | bool b => exact ⟨b, rfl⟩
  | scalar s =>
    cases h : s.wf <;> simp [checkVal, Val.ty?, h, MirTy.beq] at valid
  | enumVal t i =>
    cases (inferInstance : Decidable (enumAdmitted t = true ∧ i < t.discriminants.length)) with
    | isTrue h => simp [checkVal, Val.ty?, h, MirTy.beq] at valid
    | isFalse h => simp [checkVal, Val.ty?, h] at valid
  | tuple fields =>
    cases fields with
    | nil => simp [checkVal, Val.ty?, MirTy.beq] at valid
    | cons left rest =>
      cases rest with
      | nil => simp [checkVal, Val.ty?, MirTy.beq] at valid
      | cons right rest =>
        cases rest with
        | cons h t => simp [checkVal, Val.ty?, MirTy.beq] at valid
        | nil =>
          cases left <;> cases right <;> simp [checkVal, Val.ty?, MirTy.beq] at valid
          rename_i s b
          cases h : s.wf <;> simp [h, MirTy.beq] at valid
  | _ => simp [checkVal, Val.ty?, MirTy.beq] at valid

public theorem verify : Expected.claim := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, ?_, totalCorrectness⟩
  intro id body found
  cases id with
  | zero =>
    have same : Captured.program.bodies[0] = body := Option.some.inj found
    subst body
    refine ⟨found, rfl, ?_⟩
    intro args valid _
    change checkArgsMatch args [.bool, .bool] = true at valid
    rw [checkArgsMatch_cons_iff] at valid
    let ⟨left, rest, eq₁, ok₁, tail⟩ := valid
    rw [checkArgsMatch_cons_iff] at tail
    let ⟨right, empty, eq₂, ok₂, nil⟩ := tail
    rw [checkArgsMatch_nil_iff] at nil
    let ⟨l, hl⟩ := val_bool left ok₁
    let ⟨r, hr⟩ := val_bool right ok₂
    subst eq₁; subst eq₂; subst nil; subst hl; subst hr
    exact (totalCorrectness l r).1.1
  | succ id => cases found

end Proof
