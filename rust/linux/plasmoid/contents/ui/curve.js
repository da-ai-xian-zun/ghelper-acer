// Fan curve editing rules, a copy of Points in rust/src/curve.rs (keep the two in step): each point stays in its
// own 10 °C column, hot points may not be set too low, and the curve keeps rising.
.pragma library

var TEMP_MIN = 20;
var TEMP_MAX = 110;
var SPEED_MAX = 100;

function clamp(v, lo, hi) {
    return Math.min(hi, Math.max(lo, v));
}

// 16 bytes (eight temperatures, then the eight speeds) to {x, y}
function fromCurve(curve) {
    return { x: curve.slice(0, 8), y: curve.slice(8, 16) };
}

// Truncated to whole degrees and percent, as the Windows build saves them
function toCurve(p) {
    var trunc = function (v) { return Math.trunc(clamp(v, 0, 255)); };
    return p.x.map(trunc).concat(p.y.map(trunc));
}

// "1E-32-...", the config.json format
function toText(p) {
    return toCurve(p).map(function (b) { return (b < 16 ? "0" : "") + b.toString(16).toUpperCase(); }).join("-");
}

// Temperature column of point `index`: 30-39 °C for the first, up to 100-109 °C for the last
function column(index) {
    var min = 30 + index * 10;
    return [min, min + 9];
}

// Lowest speed allowed at a temperature
function minSpeed(x) {
    return (x - 70) * 1.2;
}

// Moves point `index` to (x, y); with `all`, shifts every point's speed by the vertical movement instead
function drag(p, index, x, y, all) {
    x = clamp(x, TEMP_MIN, TEMP_MAX);
    y = clamp(y, 0, SPEED_MAX);
    y = Math.max(y, minSpeed(x));
    var deltaY = y - p.y[index];

    var col = column(index);
    x = clamp(x, col[0], col[1]);
    p.x[index] = x;

    if (all) {
        for (var i = 0; i < 8; i++)
            p.y[i] = clamp(p.y[i] + deltaY, 0, SPEED_MAX);
    } else {
        p.y[index] = y;
        adjustLevels(p, index, x, y);
    }
}

// Moves point `index` by whole steps (keyboard)
function nudge(p, index, dx, dy) {
    var col = column(index);
    var x = clamp(p.x[index] + dx, col[0], col[1]);
    var y = clamp(p.y[index] + dy, 0, SPEED_MAX);
    y = Math.max(y, minSpeed(x));
    p.x[index] = x;
    p.y[index] = y;
    adjustLevels(p, index, x, y);
}

// Raises the points after `index` that are now below it, and lowers the ones before it that are above
function adjustLevels(p, index, x, y) {
    var i;
    if (index < 7) {
        if (y > p.y[index + 1]) {
            for (i = index + 1; i < 8; i++) {
                if (p.y[i] >= y)
                    break;
                p.y[i] = y;
            }
        }
        if (x > p.x[index + 1]) {
            for (i = index + 1; i < 8; i++) {
                if (p.x[i] >= x)
                    break;
                p.x[i] = x;
            }
        }
    }
    if (index > 0) {
        if (y <= Math.floor(p.y[index - 1])) {
            for (i = index - 1; i >= 0; i--) {
                if (p.y[i] < y)
                    break;
                p.y[i] = Math.floor(y);
            }
        }
        if (x < p.x[index - 1]) {
            for (i = index - 1; i >= 0; i--) {
                if (p.x[i] <= x)
                    break;
                p.x[i] = x;
            }
        }
    }
}
