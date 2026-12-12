# Meet Ferri — The Iron-Clad Raft Lock-Keeper

<p align="center">
  <img src="assets/mascot.png" alt="Ferri — The Ferrium Mascot" width="320">
</p>

Every great infrastructure project has a guardian spirit: Go has the **Gopher**, Rust has **Ferris the Crab**, Docker has **Moby Dock**, and **Ferrium** has **Ferri**—the iron-clad mechanic ferret who sails the distributed seas on a consensus log raft.

---

## The Lore of Ferri

In the wild, ferrets (*Mustela putorius furo*) are famous for two things: **boundless curiosity** and **stashing shiny keys in secret hiding spots**.

When autonomous AI agents began operating across production server fleets—running parallel SSH commands, syncing configs, and switching cloud environments at machine speed—chaos followed. Two agents would update the same configuration at the exact same millisecond, overwriting each other's work. Another agent would crash mid-deployment while holding a lock, freezing the entire fleet in a deadlock.

That's when **Ferri** stepped in:

1. **The Wooden Log Raft (*Raft Consensus*)**:
   Rather than trusting a single fragile notebook, Ferri lashed together a sturdy raft made of **append-only consensus logs** (`openraft`) backed by **RocksDB**. No state change is ever accepted until a quorum of logs on the raft agrees.
2. **The Glowing Golden Key (*Linearizable Key-Value Store*)**:
   In Ferri's right paw is the **Golden Key** (`ferrium get`, `ferrium put`, `ferrium scan`). Every key Ferri guards is stamped with a monotonically increasing Raft log version, ensuring that no agent ever reads stale state.
3. **The Cyan Atomic Padlock (*Compare-And-Swap & TTL Leases*)**:
   In Ferri's left paw is the **Atomic Padlock** (`ferrium cas`, `ferrium lock`). When ten AI agents race to touch `group:prod-web` at once, Ferri hands the lock—and a cryptographic **fencing token**—to the first agent in the Raft log and politely tells the other nine who holds it, why (`--intent`), and when the lease expires (`--ttl-ms`). If the holder vanishes into the fog, Ferri's timer expires the lock automatically so the fleet never stalls.
4. **The `Fe` Medallion & Mechanic Goggles (*Forged in Rust*)**:
   Around Ferri's neck hangs a forged iron medallion stamped with **`Fe`** (Atomic Number 26 — *Ferrum* / Iron), a nod to **Ferrium**'s name and its memory-safe **Rust** foundation.

---

## Symbolism at a Glance

| Element | Distributed Systems Meaning | Ferrium Primitive |
| :--- | :--- | :--- |
| **Ferret ("Ferri")** | Fast, agile keeper of stashed keys | `ferrium` CLI & `stdio` MCP server |
| **`Fe` Iron Medallion** | Forged in Rust (*Ferrum* = Iron, memory safety) | Rust + `openraft` + `RocksDB` |
| **Wooden Log Raft** | Replicated state machine & leader election | Raft consensus log & snapshots |
| **Golden Key** | Linearizable Key-Value reads & prefix scans | `ferrium get`, `put`, `delete`, `scan` |
| **Glowing Cyan Padlock** | Optimistic concurrency (CAS), TTL leases & mTLS | `ferrium cas`, `ferrium lock`, fencing tokens |

---

## Using the Mascot

The official mascot artwork lives in:
- [`assets/mascot.png`](assets/mascot.png)
- [`docs/assets/mascot.png`](docs/assets/mascot.png)
- Classic wordmark & icon SVGs remain available in [`docs/assets/logo.svg`](docs/assets/logo.svg), [`docs/assets/logo-dark.svg`](docs/assets/logo-dark.svg), and [`docs/assets/logo-icon.svg`](docs/assets/logo-icon.svg).
