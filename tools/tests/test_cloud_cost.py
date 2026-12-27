import pytest

from cloud_cost import EXPECTED, HEAVY, Usage, monthly_cost

IDLE = Usage(items=0, megabytes=0, days_kept=0, writes=0, reads=0, requests=0, cpu_ms=0)


def test_an_idle_service_costs_only_the_plan_fee():
    assert monthly_cost(1_000_000, IDLE) == {"plan": 5.0, "storage": 0, "writes": 0, "reads": 0, "requests": 0, "cpu": 0, "total": 5.0}


def test_storage_counts_only_the_days_an_item_is_kept():
    usage = Usage(items=10, megabytes=10, days_kept=3, writes=0, reads=0, requests=0, cpu_ms=0)
    # 1,000 users x 100 MB x 3/30 of a month = 10 GB-month, all of it free.
    assert monthly_cost(1_000, usage)["storage"] == 0
    assert monthly_cost(2_000, usage)["storage"] == pytest.approx(10 * 0.0185)


def test_partial_units_round_up():
    usage = Usage(items=1, megabytes=0, days_kept=0, writes=1, reads=0, requests=0, cpu_ms=0)
    assert monthly_cost(1_000_001, usage)["writes"] == 4.5


def test_heavy_use_costs_more():
    assert monthly_cost(100_000, HEAVY)["total"] > monthly_cost(100_000, EXPECTED)["total"]
