use super::support::{accepts, rejects};

#[test]
fn a_list_on_several_lines_ends_every_item_with_a_comma() {
    accepts("type Invoice = {\n id : InvoiceId ,\n amount : Decimal ,\n} ;");
    rejects(
        "type Invoice = {\n id : InvoiceId ,\n amount : Decimal\n} ;",
        "lexical.comma.multi_line",
    );
}

#[test]
fn the_rule_covers_arguments_arrays_maps_sets_and_parameters() {
    accepts("fn f ( ) -> Unit { return g (\n a ,\n b ,\n ) ; }");
    rejects(
        "fn f ( ) -> Unit { return g (\n a ,\n b\n ) ; }",
        "lexical.comma.multi_line",
    );
    rejects(
        "fn f ( ) -> Unit { return [\n a ,\n b\n] ; }",
        "lexical.comma.multi_line",
    );
    rejects(
        "fn f ( ) -> Unit { return #{\n a : 1i ,\n b : 2i\n} ; }",
        "lexical.comma.multi_line",
    );
    rejects(
        "fn f ( ) -> Unit { return #[\n a ,\n b\n] ; }",
        "lexical.comma.multi_line",
    );
    rejects(
        "fn f (\n a : Int ,\n b : Int\n) -> Unit { return ( ) ; }",
        "lexical.comma.multi_line",
    );
}

#[test]
fn the_rule_covers_import_items_variant_fields_and_arms() {
    rejects(
        "from \"x\" import {\n A ,\n B\n} ;",
        "lexical.comma.multi_line",
    );
    rejects(
        "type S =\n | A {\n x : Int ,\n y : Int\n } ;",
        "lexical.comma.multi_line",
    );
    rejects(
        "fn f ( ) -> Unit { return match x {\n A => 1i ,\n B => 2i\n } ; }",
        "lexical.comma.multi_line",
    );
}

#[test]
fn a_list_on_one_line_has_no_trailing_comma() {
    rejects(
        "fn f ( ) -> Unit { return g ( a , b , ) ; }",
        "lexical.comma.one_line",
    );
    rejects(
        "fn f ( ) -> Unit { return Invoice { id , amount : 1i , } ; }",
        "lexical.comma.one_line",
    );
    rejects("type A = { x : Int , } ;", "lexical.comma.one_line");
}

#[test]
fn an_item_that_spans_lines_makes_the_list_multi_line_when_the_closing_bracket_is_on_a_later_line()
{
    rejects(
        "fn f ( ) -> Unit { return g ( a , ( x ) => {\n return x ;\n} ) ; }",
        "lexical.comma.multi_line",
    );
    accepts("fn f ( ) -> Unit { return g ( a , ( x ) => {\n return x ;\n} , ) ; }");
    accepts("fn f ( ) -> Unit { return g ( a , ( x ) => { return x ; } ) ; }");
}

#[test]
fn a_list_spans_lines_when_the_closing_bracket_is_on_another_line_than_the_opening_one() {
    rejects(
        "fn f ( ) -> Unit { return g ( a ,\n b ) ; }",
        "lexical.comma.multi_line",
    );
    rejects(
        "fn f ( ) -> Unit { return g (\n a , b ) ; }",
        "lexical.comma.multi_line",
    );
    rejects(
        "fn f ( ) -> Unit { return g ( a ,\n b\n) ; }",
        "lexical.comma.multi_line",
    );
    accepts("fn f ( ) -> Unit { return g ( a ,\n b ,\n) ; }");
    accepts("fn f ( ) -> Unit { return g ( a , b ) ; }");
    rejects(
        "fn f ( ) -> Unit { return g ( a , b , ) ; }",
        "lexical.comma.one_line",
    );
}

#[test]
fn a_missing_comma_at_a_line_break_is_the_multi_line_rule() {
    rejects(
        "fn f ( ) -> Unit { return g (\n a\n b ,\n ) ; }",
        "lexical.comma.multi_line",
    );
}

#[test]
fn a_missing_comma_on_one_line_is_a_grammar_error() {
    rejects(
        "fn f ( ) -> Unit { return g ( a b ) ; }",
        "notation.grammar",
    );
}

#[test]
fn an_empty_list_has_no_comma() {
    accepts("fn f ( ) -> Unit { return g (\n) ; }");
}

#[test]
fn a_trailing_comma_after_the_rest_of_a_pattern_is_allowed_on_several_lines() {
    accepts("fn f ( ) -> Unit { return match x { Invoice {\n id ,\n ... ,\n} => 1i , } ; }");
}

#[test]
fn type_arguments_take_no_trailing_comma() {
    rejects(
        "fn f ( a : Map<K , V ,> ) -> Unit { return ( ) ; }",
        "lexical.comma.one_line",
    );
}

#[test]
fn a_form_no_rule_names_is_a_syntax_error_under_notation_grammar() {
    rejects("fn f ( ) -> Unit { return 1i + ; }", "notation.grammar");
}

#[test]
fn the_names_of_a_needs_or_fails_line_are_in_alphabetical_order_each_once() {
    accepts("needs Clock , Tasks fails Late , Refused fn f ( ) -> Unit { return ( ) ; }");
    rejects(
        "needs Tasks , Clock fn f ( ) -> Unit { return ( ) ; }",
        "functions.lines.order_in_line",
    );
    rejects(
        "needs Clock , Clock fn f ( ) -> Unit { return ( ) ; }",
        "functions.lines.order_in_line",
    );
    rejects(
        "fails Refused , Late fn f ( ) -> Unit { return ( ) ; }",
        "functions.lines.order_in_line",
    );
}
