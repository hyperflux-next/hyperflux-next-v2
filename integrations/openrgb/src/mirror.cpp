// SPDX-License-Identifier: GPL-2.0-only

#include "mirror.hpp"

#include "OpenRGBPluginInterface.h"
#include "RGBController.h"

#include <algorithm>
#include <string>
#include <utility>
#include <vector>

namespace hyperflux::openrgb
{
namespace
{

// UpdateZoneMode runs the zone-mode hook and then signals a whole-mode
// update on the same thread. The hook notes its mirror here so that the
// signal doesn't apply the device mode on top.
thread_local const Mirror* zone_mode_signal = nullptr;

template<typename Value>
Value field(const nlohmann::json& description, const char* key, Value fallback)
{
    const auto found = description.find(key);
    return found != description.end() && !found->is_null() ? found->get<Value>() : fallback;
}

template<typename Item, typename Convert>
std::vector<Item> items(const nlohmann::json& description, const char* key, Convert convert)
{
    std::vector<Item> result;
    const auto found = description.find(key);
    if(found != description.end() && found->is_array())
        for(const auto& item : *found)
            result.push_back(convert(item));
    return result;
}

// Mirrors an Unload left behind (MirrorSet::begin_unload). The library stays
// mapped until the next Load, and this list with it. It is never destroyed:
// at exit OpenRGB may use the host controllers later than any static here.
std::vector<std::unique_ptr<Mirror>>& retired()
{
    static auto& list = *new std::vector<std::unique_ptr<Mirror>>();
    return list;
}

// The serial number stays with a device that moves to another USB port. The
// location names the port, for a device without one.
std::string key_of(RGBController& local)
{
    const std::string serial = trimmed(local.GetSerial());
    return serial.empty() ? local.GetLocation() : serial;
}

RGBController_Setup setup_from(RGBController& local)
{
    const nlohmann::json description = RGBController::GetDeviceDescriptionJSON(&local);
    RGBController_Setup setup {};
    setup.description = field<std::string>(description, "description", {});
    setup.location = field<std::string>(description, "location", {});
    setup.name = field<std::string>(description, "name", {});
    setup.serial = field<std::string>(description, "serial", {});
    setup.vendor = field<std::string>(description, "vendor", {});
    setup.version = field<std::string>(description, "version", {});
    setup.active_mode = field<int>(description, "active_mode", 0);
    setup.flags = field<controller_flags>(description, "flags", 0U);
    setup.type = field<device_type>(description, "type", DEVICE_TYPE_UNKNOWN);
    setup.modes = items<mode>(description, "modes", RGBController::SetModeDescriptionJSON);
    setup.zones = items<zone>(description, "zones",
                              [](const nlohmann::json& item)
                              {
                                  zone result = RGBController::SetZoneDescriptionJSON(item);
                                  // The local controller owns the layout. Resizing
                                  // only the host's copy would shift LED indices.
                                  result.flags &= ~static_cast<zone_flags>(ZONE_FLAGS_MANUALLY_CONFIGURABLE);
                                  return result;
                              });
    setup.leds = items<led>(description, "leds", RGBController::SetLEDDescriptionJSON);
    return setup;
}

} // namespace

std::string trimmed(const std::string& serial)
{
    const auto first = serial.find_first_not_of(" \t\r\n");
    return first == std::string::npos ? std::string()
                                      : serial.substr(first, serial.find_last_not_of(" \t\r\n") - first + 1);
}

Mirror::Mirror(OpenRGBPluginAPIInterface& api, RGBController& local) noexcept : api_(&api), local_(&local) {}

std::unique_ptr<Mirror> Mirror::create(OpenRGBPluginAPIInterface& api, RGBController& local,
                                       const nlohmann::json& state)
{
    std::unique_ptr<Mirror> mirror(new Mirror(api, local));
    RGBController_Setup setup = setup_from(local);
    setup.object_ptr = mirror.get();
    setup.DeviceSaveMode = &Mirror::save_mode;
    setup.DeviceUpdateZoneMode = &Mirror::update_zone_mode;
    mirror->host_ = api.CreateVirtualRGBController(&setup);
    if(mirror->host_ == nullptr)
        return nullptr;
    // Registering publishes the controller to profiles and the GUI, which
    // may change it straight away. Forwarding has to be in place first.
    mirror->host_->RegisterUpdateCallback(&Mirror::host_updated, mirror.get());
    try
    {
        if(!state.is_null())
            mirror->restore(state);
    }
    catch(const nlohmann::json::exception&)
    {
        // Not something state() wrote. Profiles are files, and people edit them.
    }
    api.RegisterVirtualRGBController(mirror->host_);
    mirror->registered_ = true;
    return mirror;
}

Mirror::~Mirror()
{
    if(host_ == nullptr)
        return;
    if(registered_)
    {
        api_->UnregisterVirtualRGBController(host_);
        // OpenRGB holds its update mutex while it runs callbacks. Once this
        // returns, no forward is running or can start.
        host_->UnregisterUpdateCallback(this);
    }
    // Deleting the host controller joins its device thread. After that no
    // hook can reach this mirror.
    api_->DeleteVirtualRGBController(host_);
}

void Mirror::retire() noexcept
{
    // Both wait for an update that another thread is forwarding right now.
    api_->UnregisterVirtualRGBController(host_);
    host_->UnregisterUpdateCallback(this);
    registered_ = false;
    std::lock_guard lock(hooks_);
    local_ = nullptr;
}

nlohmann::json Mirror::state() const
{
    const int active = host_->GetActiveMode();
    if(!used_ || active < 0)
        return nullptr;
    const auto mode = static_cast<unsigned int>(active);
    auto mode_colours = nlohmann::json::array();
    for(unsigned int colour = 0; colour < host_->GetModeColorsCount(mode); ++colour)
        mode_colours.push_back(host_->GetModeColor(mode, colour));
    auto colours = nlohmann::json::array();
    for(unsigned int led = 0; lit_ && led < host_->GetLEDCount(); ++led)
        colours.push_back(host_->GetColor(led));
    return {{"mode", host_->GetModeName(mode)},
            {"speed", host_->GetModeSpeed(mode)},
            {"brightness", host_->GetModeBrightness(mode)},
            {"direction", host_->GetModeDirection(mode)},
            {"color_mode", host_->GetModeColorMode(mode)},
            {"mode_colors", mode_colours},
            {"colors", colours}};
}

// Runs before the host controller is registered, with forwarding in place:
// what it sets goes to the device like any other change.
void Mirror::restore(const nlohmann::json& state)
{
    // By name: a firmware update can add modes and move the others.
    unsigned int mode = 0;
    while(mode < host_->GetModeCount() && host_->GetModeName(mode) != state.at("mode").get<std::string>())
        ++mode;
    if(mode == host_->GetModeCount())
        return;
    host_->SetModeSpeed(mode, state.at("speed").get<unsigned int>());
    host_->SetModeBrightness(mode, state.at("brightness").get<unsigned int>());
    host_->SetModeDirection(mode, state.at("direction").get<unsigned int>());
    host_->SetModeColorMode(mode, state.at("color_mode").get<unsigned int>());
    const auto mode_colours = state.at("mode_colors").get<std::vector<RGBColor>>();
    host_->SetModeColorsCount(mode, static_cast<unsigned int>(mode_colours.size()));
    for(unsigned int colour = 0; colour < mode_colours.size(); ++colour)
        host_->SetModeColor(mode, colour, mode_colours[colour]);
    const auto colours = state.at("colors").get<std::vector<RGBColor>>();
    for(unsigned int led = 0; led < colours.size(); ++led)
        host_->SetColor(led, colours[led]);
    host_->SetActiveMode(static_cast<int>(mode));
    // All black counts here: someone turned the lights off.
    lit_ = !colours.empty();
    if(lit_)
        host_->UpdateLEDs();
}

bool Mirror::copy_colours() noexcept
{
    const unsigned int count = std::min(host_->GetLEDCount(), local_->GetLEDCount());
    bool coloured = false;
    for(unsigned int led = 0; led < count; ++led)
    {
        const RGBColor colour = host_->GetColor(led);
        coloured = coloured || colour != ToRGBColor(0, 0, 0);
        local_->SetColor(led, colour);
    }
    if(coloured)
        lit_ = true;
    return lit_;
}

void Mirror::copy_mode() noexcept
{
    const int active = host_->GetActiveMode();
    if(active < 0 || static_cast<unsigned int>(active) >= local_->GetModeCount())
        return;
    const auto mode = static_cast<unsigned int>(active);
    local_->SetModeSpeed(mode, host_->GetModeSpeed(mode));
    local_->SetModeBrightness(mode, host_->GetModeBrightness(mode));
    local_->SetModeDirection(mode, host_->GetModeDirection(mode));
    local_->SetModeColorMode(mode, host_->GetModeColorMode(mode));
    const unsigned int colours = host_->GetModeColorsCount(mode);
    local_->SetModeColorsCount(mode, colours);
    for(unsigned int colour = 0; colour < colours; ++colour)
        local_->SetModeColor(mode, colour, host_->GetModeColor(mode, colour));
    // SetActiveMode queues the update on the local device thread.
    local_->SetActiveMode(active);
}

void Mirror::copy_zone_mode(unsigned int zone) noexcept
{
    if(zone >= local_->GetZoneCount())
        return;
    const int active = host_->GetZoneActiveMode(zone);
    if(active >= 0 && static_cast<unsigned int>(active) < local_->GetZoneModeCount(zone))
    {
        const auto mode = static_cast<unsigned int>(active);
        local_->SetZoneModeSpeed(zone, mode, host_->GetZoneModeSpeed(zone, mode));
        local_->SetZoneModeBrightness(zone, mode, host_->GetZoneModeBrightness(zone, mode));
        local_->SetZoneModeDirection(zone, mode, host_->GetZoneModeDirection(zone, mode));
        local_->SetZoneModeColorMode(zone, mode, host_->GetZoneModeColorMode(zone, mode));
        const unsigned int colours = host_->GetZoneModeColorsCount(zone, mode);
        local_->SetZoneModeColorsCount(zone, mode, colours);
        for(unsigned int colour = 0; colour < colours; ++colour)
            local_->SetZoneModeColor(zone, mode, colour, host_->GetZoneModeColor(zone, mode, colour));
    }
    local_->SetZoneActiveMode(zone, active);
}

void Mirror::host_updated(void* object, unsigned int reason, void*) noexcept
{
    auto* mirror = static_cast<Mirror*>(object);
    if(mirror == nullptr)
        return;
    if(reason == RGBCONTROLLER_UPDATE_REASON_UPDATELEDS)
    {
        // Covers UpdateLEDs, UpdateZoneLEDs and UpdateSingleLED. The device
        // I/O happens on the local controller's own thread.
        if(!mirror->copy_colours())
            return;
        mirror->local_->UpdateLEDs();
        mirror->used_ = true;
    }
    else if(reason == RGBCONTROLLER_UPDATE_REASON_UPDATEMODE)
    {
        if(zone_mode_signal == mirror)
        {
            zone_mode_signal = nullptr;
            return;
        }
        mirror->copy_mode();
        mirror->used_ = true;
    }
}

void Mirror::update_zone_mode(void* object, int zone) noexcept
{
    auto* mirror = static_cast<Mirror*>(object);
    if(mirror == nullptr || zone < 0)
        return;
    std::lock_guard lock(mirror->hooks_);
    if(mirror->local_ == nullptr)
        return;
    zone_mode_signal = mirror;
    mirror->copy_zone_mode(static_cast<unsigned int>(zone));
}

void Mirror::save_mode(void* object) noexcept
{
    // The host has applied the mode through UpdateMode before it saves.
    auto* mirror = static_cast<Mirror*>(object);
    if(mirror == nullptr)
        return;
    std::lock_guard lock(mirror->hooks_);
    if(mirror->local_ != nullptr)
        mirror->local_->SaveMode();
}

MirrorSet::MirrorSet(OpenRGBPluginAPIInterface& api) noexcept : api_(&api)
{
    retired().clear();
}

void MirrorSet::add(RGBController& local)
{
    if(unloading_ || mirrors_.contains(&local))
        return;
    nlohmann::json state;
    {
        std::lock_guard lock(mutex_);
        if(const auto found = states_.find(key_of(local)); found != states_.end())
            state = *found;
    }
    // Registering runs OpenRGB's own code. The lock mustn't be held for that.
    auto mirror = Mirror::create(*api_, local, state);
    std::lock_guard lock(mutex_);
    if(mirror != nullptr)
        mirrors_.emplace(&local, std::move(mirror));
}

void MirrorSet::remove(RGBController& local) noexcept
{
    std::unique_ptr<Mirror> mirror;
    {
        std::lock_guard lock(mutex_);
        const auto found = mirrors_.find(&local);
        if(found == mirrors_.end())
            return;
        remember(local, *found->second);
        mirror = std::move(found->second);
        mirrors_.erase(found);
    }
    if(!unloading_)
        return;
    mirror->retire();
    retired().push_back(std::move(mirror));
}

void MirrorSet::clear() noexcept
{
    while(!mirrors_.empty())
        remove(*mirrors_.begin()->first);
}

nlohmann::json MirrorSet::save()
{
    std::lock_guard lock(mutex_);
    for(const auto& [local, mirror] : mirrors_)
        remember(*local, *mirror);
    return states_;
}

void MirrorSet::load(const nlohmann::json& states)
{
    std::lock_guard lock(mutex_);
    if(states.is_object())
        states_.update(states);
}

// Called with mutex_ held.
void MirrorSet::remember(RGBController& local, const Mirror& mirror)
{
    if(auto state = mirror.state(); !state.is_null())
        states_[key_of(local)] = std::move(state);
}

} // namespace hyperflux::openrgb
