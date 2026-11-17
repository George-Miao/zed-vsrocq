Definition custom : term := [le|
  let "b" = "new_buffer" 3;
  let "f" = "new_file" ();
  let ("b", "joined") =
    withmut "b" (Λ 1 . λ "d" : (TMut 1 buffer_type) .
      join(λ_ . ("read_into"[1]) "f" "d", λ_ . "work" 7));
  let ("file_result", "worked") = "joined";
  let ("f", "read") = "file_result";
  ("b", ("f", ("read", "worked")))
|].

Definition after_custom : nat := 0.

Example after_proof : True.
Proof. exact I. Qed.
