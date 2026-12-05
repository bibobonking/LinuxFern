// Small motion effects. ease() already respects the "disable animations" setting.
import Clutter from 'gi://Clutter';

export const FAST = 130;
export const NORMAL = 220;

// Grows an icon into place with a slight overshoot.
export function popIn(item, delay = 0) {
    item.remove_all_transitions();
    item.set_pivot_point(0.5, 0.5);
    item.set_scale(0.3, 0.3);
    item.ease({
        scale_x: 1,
        scale_y: 1,
        delay,
        duration: NORMAL + 60,
        mode: Clutter.AnimationMode.EASE_OUT_BACK,
    });
}

// Moves an actor from where it was (dx, dy away) to where it is now.
export function slideFrom(actor, dx, dy) {
    actor.remove_all_transitions();
    actor.set_scale(1, 1);
    actor.set_translation(dx, dy, 0);
    actor.ease({
        translation_x: 0,
        translation_y: 0,
        duration: NORMAL,
        mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
    });
}

export function scaleTo(actor, scale, duration = FAST) {
    actor.ease({
        scale_x: scale,
        scale_y: scale,
        duration,
        mode: Clutter.AnimationMode.EASE_OUT_QUAD,
    });
}
