from baseline import missed_moments


def test_a_moment_is_found_only_by_a_frame_inside_its_window():
    moments = [{"id": "a", "from": 1, "to": 2}, {"id": "b", "from": 5, "to": 6}]
    assert missed_moments(moments, [1.0, 6.0]) == ["b"]
