#pragma once

#include <cmath>
#include <cstddef>
#include <cstdint>

// Main-thread cache. A selection change preserves the playlist total; an item/content change
// invalidates both. A worker result can be used only for the scope and version it started for.
struct status_totals {
	struct slot {
		uint64_t version = 0;
		double seconds = -1;
		bool ready = false;
	};
	slot all, selected;

	slot& for_scope(bool selection) { return selection ? selected : all; }

	void invalidate(bool content) {
		++selected.version;
		selected.ready = false;
		if (content) {
			++all.version;
			all.ready = false;
		}
	}

	bool finish(bool selection, uint64_t version, double seconds) {
		auto& entry = for_scope(selection);
		if (entry.version != version) return false;
		entry.seconds = seconds;
		entry.ready = true;
		return true;
	}
};

inline double status_duration(double sum, double length) {
	if (!std::isfinite(length) || length <= 0) return sum;
	const double total = sum + length;
	return std::isfinite(total) ? total : sum;
}

inline bool status_uses_selection(std::size_t count) { return count > 1; }
inline bool status_sums_inline(std::size_t count) { return count <= 256; }
