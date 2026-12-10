"""Use the native 32-bit Phase40 expression lowerer with explicit Python bindings."""
from pathlib import Path
from .native_logic import project_state, tuple_expr

U32 = 32


def _project_event_context(root, phase, event):
    gpio, scheduler = project_state(root, "direct_word", request={
        "phase": phase, "event": event, "action": "context",
    })
    return tuple_expr(gpio), {k: tuple_expr(v) for k, v in scheduler.items()}


class DirectLowerer:
    def __init__(self, phase, event, target, target_q=None, reg_bindings=None, *, root=None,
                 gpio_values=None, sched_values=None):
        self.phase, self.event, self.target = phase, event, target
        self.target_q, self.reg_bindings = target_q or {}, reg_bindings or {}
        if gpio_values is None or sched_values is None:
            if root is None:
                raise ValueError("DirectLowerer requires project/scheduler context; pass root or explicit bindings")
            gpio_values, sched_values = _project_event_context(root, phase, event)
        self.gpio = tuple(gpio_values)
        self.sched = {str(k): v for k, v in sched_values.items()}
        self._root = Path.cwd() if root is None else Path(root)
        fields = self._evaluate("prepare")
        self.storage, self.pbasis, self.alias = (fields[k] for k in ("storage", "pbasis", "alias"))
        self._regmemo, self._basismemo, self._exprmemo = {}, {}, {}

    def _evaluate(self, action, **options):
        bindings = {(self.target, bit): value for bit, value in self.target_q.items()}
        bindings.update(self.reg_bindings)
        return project_state(self._root, "direct_word", request={
            "phase": self.phase, "event": self.event, "action": action,
            "bindings": [[r, b, v] for (r, b), v in bindings.items()],
            "gpio": self.gpio, "scheduler": self.sched, **options,
        })

    def regvec(self, r):
        r = str(r)
        if r not in self._regmemo:
            if r not in self.storage:
                raise KeyError(r)
            self._regmemo[r] = tuple_expr(self._evaluate("register", register=r))
        return self._regmemo[r]

    def expr(self, e):
        key = repr(e)
        if key not in self._exprmemo:
            if e[0] == "GPIO_INPUT":
                return self.gpio
            if e[0] == "REG":
                return self.regvec(e[1])
            self._exprmemo[key] = tuple_expr(self._evaluate("expression", expression=e))
        return self._exprmemo[key]

    def basis(self, bid):
        bid = str(bid)
        if bid not in self._basismemo:
            if bid not in self.alias and bid not in self.pbasis:
                raise KeyError(bid)
            self._basismemo[bid] = tuple_expr(self._evaluate("predicate", predicate=bid))
        return self._basismemo[bid]


def _standalone(phase, entry, architecture=None):
    try:
        return project_state(Path.cwd(), "standalone_direct", phase=phase, entry=entry, architecture=architecture)
    except ValueError as exc:
        if str(exc).startswith("key:"):
            raise KeyError(str(exc)[4:]) from exc
        if str(exc).startswith("missing storage row "):
            raise StopIteration from exc
        raise


def derive_direct_single_edge_contract(phase: dict, entry: dict, reset_input="reset"):
    return _standalone(phase, entry)


def derive_direct_phase_split_contracts(phase: dict, dhir: dict, entry: dict):
    return _standalone(phase, entry, dhir)
