; Independent model of runner/src/bounds.rs key() over every binary32 input.
; A counterexample would let integer bounds misclassify a finite coordinate.
(set-logic QF_FPBV)
(define-sort Word () (_ BitVec 32))
(define-fun value ((x Word)) (_ FloatingPoint 8 24) ((_ to_fp 8 24) x))
(define-fun magnitude ((x Word)) Word (bvand x #x7fffffff))
(define-fun accepted ((x Word)) Bool (bvult (magnitude x) #x7f800000))
(define-fun finite ((x Word)) Bool
    (not (or (fp.isNaN (value x)) (fp.isInfinite (value x)))))
(define-fun key ((x Word)) Word
    (ite (bvugt x #x80000000) (bvnot x) (bvor (magnitude x) #x80000000)))
(declare-const x Word)
(declare-const y Word)
(push)
(assert (distinct (accepted x) (finite x)))
(check-sat)
(pop)
(assert (and (finite x) (finite y)))
(push)
(assert (distinct (fp.lt (value x) (value y)) (bvult (key x) (key y))))
(check-sat)
(pop)
(assert (distinct (fp.eq (value x) (value y)) (= (key x) (key y))))
(check-sat)
