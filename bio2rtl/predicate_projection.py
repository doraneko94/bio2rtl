"""Map semantic predicates onto the circuit's recovered state and GPIO inputs."""
from pathlib import Path

from .native_logic import project_state, projected_expr


def _semantic_ast(expr):
    # The semantic IR uses JSON arrays. Python tuples denote synthesized physical expressions.
    if isinstance(expr, tuple):
        return None
    return [_semantic_ast(part) for part in expr] if isinstance(expr, list) else expr


def project_predicate_expression(root: Path, expr, predicate_id: str | None = None):
    value = project_state(root, "project_expression", expression=_semantic_ast(expr),
                          predicate_id=str(predicate_id) if predicate_id else None, python_types=True)
    return projected_expr(value)


def project_predicate_basis(root: Path) -> dict:
    result = project_state(root, "project_basis", python_types=True)
    for row in result["projected"]:
        row["physical_expression"] = projected_expr(row["physical_expression"])
    return result
