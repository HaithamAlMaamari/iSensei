"""iSensei sidecar.

Runs as a child process of the Tauri app and talks over stdio JSON-RPC (WP3).
It never opens a network port of its own, and never clicks or types.
"""

__version__ = "0.1.0"
