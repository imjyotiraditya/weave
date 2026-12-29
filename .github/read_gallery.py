"""Reads the gallery as a screen reader does, and presses a button in it."""

import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi


def nodes(node):
    yield node
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child:
            yield from nodes(child)


def gallery():
    found = [node for node in nodes(Atspi.get_desktop(0))]
    return [(node.get_role_name(), node.get_name(), node) for node in found]


def wait_for(role, name):
    for _ in range(50):
        for found_role, found_name, node in gallery():
            if (found_role, found_name) == (role, name):
                return node
        time.sleep(0.2)
    for found_role, found_name, _ in gallery():
        print(found_role, repr(found_name))
    sys.exit(f"there is no {role} {name!r}")


wait_for("label", "0")
wait_for("slider", "Level")
wait_for("push button", "Add ten").get_action_iface().do_action(0)
wait_for("label", "10")
for role, name, _ in gallery():
    print(role, repr(name))
