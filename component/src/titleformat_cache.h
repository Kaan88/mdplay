#pragma once

#include <map>
#include <optional>
#include <string>
#include <string_view>
#include <utility>

// Main-thread compiled title formats. Remember failed compiles too. A changing status
// script has one slot for its draft and another for the fallback, never a column's slot; the
// window title's and the icon's tooltip's scripts have one each (`get_own`).
template<class Script> class titleformat_cache {
public:
	template<class Compile> Script get_shared(const char* text, Compile compile) {
		auto it = shared.find(std::string_view(text));
		if (it != shared.end()) return it->second;
		auto obj = compile(text);
		if (shared.size() >= 256) shared.clear();
		shared.emplace(text, obj);
		return obj;
	}

	template<class Compile> Script get_status(const char* text, bool fallback, Compile compile) {
		auto& entry = status[fallback ? 1 : 0];
		if (entry && entry->first == text) return entry->second;
		entry.emplace(text, compile(text));
		return entry->second;
	}

	// The window title's script (slot 0) and the notification area icon's (slot 1): one slot
	// each, so a draft typed in the Look dialog replaces only its own and never a column's.
	template<class Compile> Script get_own(const char* text, int slot, Compile compile) {
		auto& entry = own[slot == 1 ? 1 : 0];
		if (entry && entry->first == text) return entry->second;
		entry.emplace(text, compile(text));
		return entry->second;
	}

	void clear() {
		shared.clear();
		for (auto& entry : status) entry.reset();
		for (auto& entry : own) entry.reset();
	}

private:
	std::map<std::string, Script, std::less<>> shared;
	std::optional<std::pair<std::string, Script>> status[2];
	std::optional<std::pair<std::string, Script>> own[2];
};
