"""Caching."""

from __future__ import annotations

import os
import re
import sys
from pathlib import Path
from time import time


def _default_user_cache_dir() -> Path:  # pragma: no cover
    """Default user cache directory for uromyces."""
    appname = "uromyces"
    if sys.platform == "win32":
        base = os.environ.get("LOCALAPPDATA") or Path.home() / "AppData/Local"
        return Path(base) / appname / "Cache"
    if sys.platform == "darwin":
        return Path.home() / "Library/Caches" / appname
    xdg_cache_home = os.environ.get("XDG_CACHE_HOME")
    if xdg_cache_home and Path(xdg_cache_home).is_absolute():
        return Path(xdg_cache_home) / appname
    return Path.home() / ".cache" / appname


DAY_IN_SECONDS = 3600 * 24
MAX_AGE_IN_DAYS = 7

# Cache entries are named by a hex BLAKE3 digest (see src/cache.rs).
_CACHE_ENTRY_NAME = re.compile(r"[0-9a-f]{64}")


class Cache:
    """Configures the on-disk cache for uromyces.

    When used with this class, we store caches in the standard cache directory
    for the current OS. On initialisation, we remove all cache entries that
    have not been used for 7 days. Other files in the directory are left alone.
    """

    def __init__(self, directory: Path | None = None) -> None:
        self.directory = (directory or _default_user_cache_dir()).resolve()
        self.directory.mkdir(parents=True, exist_ok=True)
        self._clear_older_cache_entries()

    def _clear_older_cache_entries(self) -> None:
        """Clear cache entries that have not been used for 7 days.

        Reading a cache entry does not change its modification time, so we use
        the access time as well where the filesystem records it.
        """
        now = time()
        for file in self.directory.iterdir():
            if not _CACHE_ENTRY_NAME.fullmatch(file.name):
                continue
            try:
                stat = file.stat()
                last_used = max(stat.st_atime, stat.st_mtime)
                if (now - last_used) / DAY_IN_SECONDS >= MAX_AGE_IN_DAYS:
                    file.unlink(missing_ok=True)
            except OSError:
                # Another process might be clearing the cache concurrently, or
                # this might be a directory - either way, just skip it.
                continue
