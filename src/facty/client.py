"""The store is the only substrate (ADR-0019) — the client interface survives.

Historical note: this module was the TerminusDB REST client (ADR-0005's
cleanroom stack). The substrate migrated to git as the system of record
with LadybugDB as the embedded query view (ADR-0019); every importer
(`from .client import Client, TerminusError`) keeps working through this
shim. The reasoning layer — rules.py, the WOQL AST builders (woql.py,
the rule DSL compiler output), the pure-Python evaluator (woql_eval.py)
and the Cypher translator (woql2cypher.py) — never changed: the
deterministic code is the symbolic layer, whichever store sits beneath.
"""

from .store import GitLadybugClient as Client
from .store import StoreError as TerminusError  # the error currency, renamed

__all__ = ["Client", "TerminusError"]
