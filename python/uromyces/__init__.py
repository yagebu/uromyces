"""Uromyces is project to use Rust to implement parts of Beancount."""

from __future__ import annotations

from typing import TYPE_CHECKING

from uromyces import _uromyces
from uromyces._cache import Cache
from uromyces._plugins import run
from uromyces._types import Directive
from uromyces._uromyces import Amount
from uromyces._uromyces import Balance
from uromyces._uromyces import Close
from uromyces._uromyces import Commodity
from uromyces._uromyces import Cost
from uromyces._uromyces import CostSpec
from uromyces._uromyces import Custom
from uromyces._uromyces import CustomValue
from uromyces._uromyces import Document
from uromyces._uromyces import EntryMeta
from uromyces._uromyces import Event
from uromyces._uromyces import Ledger
from uromyces._uromyces import Note
from uromyces._uromyces import Open
from uromyces._uromyces import Pad
from uromyces._uromyces import Posting
from uromyces._uromyces import PostingMeta
from uromyces._uromyces import Price
from uromyces._uromyces import Query
from uromyces._uromyces import RawAmount
from uromyces._uromyces import RawPosting
from uromyces._uromyces import RawTransaction
from uromyces._uromyces import summarize_clamp
from uromyces._uromyces import Transaction

if TYPE_CHECKING:
    from pathlib import Path


__all__ = [  # noqa: RUF022
    # Entries
    "Balance",
    "Close",
    "Commodity",
    "Custom",
    "Document",
    "Event",
    "Note",
    "Open",
    "Pad",
    "Price",
    "Query",
    "Transaction",
    # Other classes
    "Amount",
    "Cache",
    "Cost",
    "CustomValue",
    "Directive",
    "EntryMeta",
    "Ledger",
    "Posting",
    "PostingMeta",
    # Unbooked entries
    "CostSpec",
    "RawAmount",
    "RawPosting",
    "RawTransaction",
    # Functions
    "convert_entries",
    "convert_options",
    "load_file",
    "load_string",
    "summarize_clamp",
]


try:
    from fava.beans import abc

    # Register
    abc.Posting.register(Posting)

    # Register entry types
    abc.Balance.register(Balance)
    abc.Close.register(Close)
    abc.Commodity.register(Commodity)
    abc.Custom.register(Custom)
    abc.Document.register(Document)
    abc.Event.register(Event)
    abc.Note.register(Note)
    abc.Open.register(Open)
    abc.Pad.register(Pad)
    abc.Price.register(Price)
    abc.Query.register(Query)
    abc.Transaction.register(Transaction)
except ImportError:  # pragma: no cover
    # Nothing to register if Fava is not installed
    pass


def load_file(filename: Path | str, cache: Cache | None = None) -> Ledger:
    """Load a Beancount file.

    Args:
        filename: The string filename to load.
        cache: If given, cache (and reuse) parse results.

    Returns:
        The ledger.
    """
    ledger = _uromyces.load_file(
        str(filename), str(cache.directory) if cache else None
    )
    run(ledger)
    ledger.run_validations()
    return ledger


def load_string(string: str, filename: Path | str | None = None) -> Ledger:
    """Load a Beancount file.

    Args:
        string: The string to load.
        filename: The filename to use for the ledger.

    Returns:
        The ledger.
    """
    ledger = _uromyces.load_string(
        string, str(filename) if filename else "<string>"
    )
    run(ledger)
    ledger.run_validations()
    return ledger
