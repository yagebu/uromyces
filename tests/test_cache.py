from __future__ import annotations

import os
from pathlib import Path
from time import time
from typing import TYPE_CHECKING

from uromyces._cache import _default_user_cache_dir
from uromyces._cache import Cache
from uromyces._cache import DAY_IN_SECONDS

if TYPE_CHECKING:
    import pytest

ENTRY_NAME = "a" * 64
OTHER_ENTRY_NAME = "b" * 64


def _touch(path: Path, *, days_ago: float) -> None:
    path.write_bytes(b"")
    timestamp = time() - days_ago * DAY_IN_SECONDS
    os.utime(path, (timestamp, timestamp))


def test_cache_clears_old_entries_only(tmp_path: Path) -> None:
    _touch(tmp_path / ENTRY_NAME, days_ago=8)
    _touch(tmp_path / OTHER_ENTRY_NAME, days_ago=1)
    _touch(tmp_path / "ledger.beancount", days_ago=30)
    # A directory that looks like an entry can't be unlinked and is skipped.
    directory = tmp_path / ("c" * 64)
    directory.mkdir()
    old = time() - 8 * DAY_IN_SECONDS
    os.utime(directory, (old, old))

    Cache(tmp_path)

    assert sorted(p.name for p in tmp_path.iterdir()) == sorted(
        [OTHER_ENTRY_NAME, "ledger.beancount", "c" * 64]
    )


def test_cache_keeps_recently_read_entries(tmp_path: Path) -> None:
    entry = tmp_path / ENTRY_NAME
    _touch(entry, days_ago=8)
    stat = entry.stat()
    os.utime(entry, (time(), stat.st_mtime))

    Cache(tmp_path)

    assert entry.exists()


def test_cache_directory_is_absolute(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.chdir(tmp_path)
    cache = Cache(Path("cache"))
    assert cache.directory == tmp_path / "cache"
    assert cache.directory.is_dir()


def test_default_cache_dir_xdg(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr("sys.platform", "linux")
    monkeypatch.setenv("XDG_CACHE_HOME", str(tmp_path))
    assert _default_user_cache_dir() == tmp_path / "uromyces"

    monkeypatch.setenv("XDG_CACHE_HOME", "relative/path")
    assert _default_user_cache_dir().is_absolute()
