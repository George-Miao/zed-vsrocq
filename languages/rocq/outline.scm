; Original queries for this extension, licensed under MIT.
(theorem_command (ident_decl (ident) @name)) @item
(definition_command (ident_decl (ident) @name)) @item
(fixpoint_command (ident_decl (ident) @name)) @item
(inductive_command (inductive_definition name: (ident) @name)) @item
(section_command (ident) @name) @item
(module_command (ident) @name) @item
(ltac_definition "Ltac" @context name: (ident) @name) @item
(notation_command "Notation" @context (notation_declaration notation: (string) @name)) @item
(reserved_notation_command "Reserved" @context "Notation" @context notation: (string) @name) @item
