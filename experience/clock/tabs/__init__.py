"""Tab page mixins for Balonix Uhr."""

from .alarm_tab import AlarmTabMixin
from .pomodoro_tab import PomodoroTabMixin
from .stopwatch_tab import StopwatchTabMixin
from .timer_tab import TimerTabMixin
from .world_tab import WorldTabMixin

__all__ = [
    "AlarmTabMixin",
    "PomodoroTabMixin",
    "StopwatchTabMixin",
    "TimerTabMixin",
    "WorldTabMixin",
]
