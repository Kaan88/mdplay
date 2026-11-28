#pragma once

#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <memory>

inline bool status_sums_inline(std::size_t count) { return count <= 256; }

// Main-thread cache. A selection change preserves the playlist total; an item/content change
// invalidates both. A worker result can be used only for the scope and version it started for.
template<class Abort> struct status_totals {
	struct slot {
		uint64_t version = 0;
		double seconds = -1;
		bool ready = false;
	};
	slot all, selected;
	struct job {
		bool selection;
		uint64_t version;
		Abort abort;
		std::atomic<bool> post_failed{false};

		job(bool selection, uint64_t version) : selection(selection), version(version) {}
		void failed_to_post() { post_failed.store(true, std::memory_order_release); }
	};
	using ticket = std::shared_ptr<job>;
	enum class action { cached, inline_sum, wait, start };
	struct completion { bool installed, notify; };

	slot& for_scope(bool selection) { return selection ? selected : all; }

	void invalidate(bool content) {
		++selected.version;
		selected.ready = false;
		if (content) {
			++all.version;
			all.ready = false;
			if (work) work->abort.abort();
		}
	}

	bool finish(bool selection, uint64_t version, double seconds) {
		auto& entry = for_scope(selection);
		if (entry.version != version || !std::isfinite(seconds) || seconds < 0) return false;
		entry.seconds = seconds;
		entry.ready = true;
		return true;
	}

	action request(bool selection, std::size_t count) {
		wanted_selection = selection;
		// Only main owns the pointer. A lost post releases the slot on the next ask,
		// without touching the pointer or the rest of the cache from the worker.
		if (work && work->post_failed.load(std::memory_order_acquire)) work.reset();
		if (for_scope(selection).ready) return action::cached;
		if (status_sums_inline(count)) return action::inline_sum;
		return work ? action::wait : action::start;
	}

	ticket start(bool selection) {
		work = std::make_shared<job>(selection, for_scope(selection).version);
		return work;
	}

	void abandon(const ticket& who) {
		if (work == who) work.reset();
	}

	completion complete(const ticket& who, double seconds) {
		if (work != who) return {false, false};
		work.reset();
		const bool stale = for_scope(who->selection).version != who->version;
		const bool installed = finish(who->selection, who->version, seconds);
		// A failed sum for the requested scope waits for the next event; immediately
		// re-asking would loop on a persistent failure. A newly wanted scope can proceed.
		return {installed, installed || stale || wanted_selection != who->selection};
	}

	void shutdown() {
		invalidate(true);
		work.reset();
	}

private:
	ticket work;
	bool wanted_selection = false;
};

// These are the actual SDK callback bodies; the pure test substitutes a base with the
// same three signatures and observes the order in which invalidation and relay happen.
template<class Base, class Mask, class Size> class status_playlist_events : public Base {
public:
	using Base::Base;
	void on_items_removed(const Mask&, Size, Size) final {
		status_invalidate(true);
		playlist_changed();
	}
	void on_playlist_switch() final {
		status_invalidate(true);
		playlist_changed();
	}
	void on_items_selection_change(const Mask&, const Mask&) final {
		status_invalidate(false);
		selection_changed();
	}

protected:
	virtual void status_invalidate(bool content) = 0;
	virtual void playlist_changed() = 0;
	virtual void selection_changed() = 0;
};

inline double status_duration(double sum, double length) {
	if (!std::isfinite(length) || length <= 0) return sum;
	const double total = sum + length;
	return std::isfinite(total) ? total : sum;
}

inline bool status_uses_selection(std::size_t count) { return count > 1; }

template<class Playback> uint32_t status_flags(bool locked, Playback* playback) {
	return (locked ? 1u : 0u) | (playback->get_stop_after_current() ? 2u : 0u);
}
