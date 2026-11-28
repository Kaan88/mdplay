#pragma once

#include <map>
#include <optional>
#include <string>
#include <string_view>
#include <utility>

// Main-thread compiled title formats. Remember failed compiles too. A changing status
// script has one slot for its draft and another for the fallback, never a column's slot.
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

	void clear() {
		shared.clear();
		for (auto& entry : status) entry.reset();
	}

private:
	std::map<std::string, Script, std::less<>> shared;
	std::optional<std::pair<std::string, Script>> status[2];
};
