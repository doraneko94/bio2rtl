from __future__ import annotations
from dataclasses import dataclass
from functools import lru_cache
from .native_logic import request, tuple_expr
import ast
import math
import sys

Expr = tuple

def C(v: int)->Expr: 
    return ('CONST', int(bool(v)))
def V(n: str)->Expr: 
    return ('VAR', n)
def N(a: Expr)->Expr: 
    return ('NOT', a)
def A(*xs: Expr)->Expr: 
    return ('AND', tuple(xs))
def O(*xs: Expr)->Expr: 
    return ('OR', tuple(xs))
def X(a: Expr, b: Expr)->Expr: 
    return ('XOR', a, b)
def XN(a: Expr, b: Expr)->Expr: 
    return ('XNOR', a, b)
def M(s: Expr, a: Expr, b: Expr)->Expr: 
    return ('MUX', s, a, b)

def canon(e: Expr)->Expr: 
    return tuple_expr(request(None, "boolean_proof", {"kind":"canon", "expression":e}))


def parse_bool(text: str)->Expr: 
    # Let Python validate its own expression grammar and normalize literal and identifier spellings.
    node = ast.parse(text, mode="eval").body
    try:
        return tuple_expr(request(None, "boolean_proof", {"kind": "infix", "text": ast.unparse(node)}))
    except ValueError as exc:
        raise ValueError(ast.dump(node)) from exc


@dataclass
class Cell: 
    typ: str
    out: str
    pins: dict[str, str]

@lru_cache(maxsize=64)
def _manual_pins(inputs):
    return request(None, "manual_pins", inputs)

class BooleanMapper: 
    def __init__(self, area: dict[str, float], complements: dict[str, str]|None = None): 
        self.area = area
        self.complements = complements or {}
        self.cells: list[Cell] = []
        self.memo = {}
        self.n = 0
    def _new(self, p = 'n'): 
        self.n+=1
        return f'{p}_{self.n:04d}'
    def _cell(self, typ: str, out: str|None = None, **pins): 
        out = out or self._new('n')
        values = tuple(pins.values())
        layout = _manual_pins(tuple(pins))["pins"]
        self.cells.append(Cell(typ, out, {pin: out if i is None else values[i] for pin, i in layout}))
        return out
    def _inv(self, net): 
        layout = _manual_pins(None)
        return self._cell(layout["type"], **{pin: net for pin, i in layout["pins"] if i is not None})
    def map(self, e: Expr, neg: bool = False)->str: 
        step = request(None, "map_step", {
            "expression": e, "negative": bool(neg), "complements": self.complements, "first_gate": self.n,
            "memo": [(expr, negative, net) for (expr, negative), net in self.memo.items()],
        })
        self.cells.extend(Cell(**c) for c in step["cells"])
        self.n += len(step["cells"])
        self.memo.update(((tuple_expr(expr), negative), net) for expr, negative, net in step["memo"])
        return step["net"]

    def total_area(self): 
        if type(self.area) is dict and all(type(c) is int or (type(c) is float and math.isfinite(c))
                                           for c in self.area.values()):
            total = request(None, "cell_area", {"costs": [self.area[c.typ] for c in self.cells],
                                                "compensated": sys.version_info >= (3, 12)})
            if total is not None:
                return total
        # Caller-defined numbers such as Decimal implement addition in Python.
        return sum(self.area[c.typ] for c in self.cells)

def eval_expr(e: Expr, env: dict[str, int])->int: 
    try:
        return request(None, "boolean_proof", {"kind":"evaluate", "expression": e,
                                               "env": {k: int(bool(v)) for k,v in env.items()}})
    except ValueError as exc:
        if str(exc).startswith("unknown proof input "):
            raise KeyError(str(exc).removeprefix("unknown proof input ")) from exc
        raise
