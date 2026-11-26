#pragma once
#include <exception>

// console::complain can throw while formatting or reporting the original error. A sibling
// catch (...) does not cover the body of a catch handler. Reporting is best-effort (D-007).
inline void mdplay_report_exception(const std::exception& e) noexcept {
    try { console::complain("mdplay", e); } catch (...) {}
}

#define MDP_TRY try {
#define MDP_CATCH(dflt) } catch (std::exception const& e) { mdplay_report_exception(e); return dflt; } catch (...) { return dflt; }
#define MDP_CATCH_VOID } catch (std::exception const& e) { mdplay_report_exception(e); } catch (...) {}
