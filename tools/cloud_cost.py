"""Estimate the monthly cost of Lookhere's shared cloud service on Cloudflare.

Prices were read on 2026-12-27:
https://developers.cloudflare.com/r2/pricing/ (storage uses the price from 1 January 2027)
https://developers.cloudflare.com/workers/platform/pricing/
"""

import math
from dataclasses import dataclass

PLAN = 5.0
MILLION = 1_000_000


@dataclass(frozen=True)
class Usage:
    """What one active user does in a month."""

    items: float  # takes relayed plus links made
    megabytes: float  # size of one item
    days_kept: float
    writes: float  # stored objects written per item
    reads: float  # stored objects read per item
    requests: float  # all calls to the service, including checks for new takes
    cpu_ms: float  # per call


# Each check for a new take reads storage once, so stored reads include the requests.
EXPECTED = Usage(items=15, megabytes=5, days_kept=7, writes=2, reads=6, requests=500, cpu_ms=2)
HEAVY = Usage(items=45, megabytes=15, days_kept=7, writes=2, reads=20, requests=1500, cpu_ms=2)


def _billed(amount: float, free: float, unit: float, price: float) -> float:
    # Rounding first keeps float noise from adding a whole unit.
    return max(0, math.ceil(round((amount - free) / unit, 6))) * price


def monthly_cost(users: int, usage: Usage) -> dict[str, float]:
    items = users * usage.items
    requests = users * usage.requests
    gigabyte_months = items * usage.megabytes / 1000 * usage.days_kept / 30
    cost = {
        "plan": PLAN,
        "storage": _billed(gigabyte_months, 10, 1, 0.0185),
        "writes": _billed(items * usage.writes, MILLION, MILLION, 4.50),
        "reads": _billed(items * usage.reads + requests, 10 * MILLION, MILLION, 0.36),
        "requests": _billed(requests, 10 * MILLION, MILLION, 0.30),
        "cpu": _billed(requests * usage.cpu_ms, 30 * MILLION, MILLION, 0.02),
    }
    return cost | {"total": sum(cost.values())}


def main() -> None:
    print(f"{'users':>9} {'expected':>10} {'heavy':>10}")
    for users in (100, 1_000, 10_000, 100_000, 1_000_000):
        print(f"{users:>9,} {monthly_cost(users, EXPECTED)['total']:>10,.2f} {monthly_cost(users, HEAVY)['total']:>10,.2f}")


if __name__ == "__main__":
    main()
