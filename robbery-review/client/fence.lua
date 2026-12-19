FXRobFenceClient = FXRobFenceClient or {}

local fencePed = nil
local forgerPed = nil
local forgerSpawnSeq = 0
local fenceOpen = false
local forgerOpen = false

FXRobFenceClient.clearNpc = function()
    if fencePed and DoesEntityExist(fencePed) then
        exports.ox_target:removeLocalEntity(fencePed)
        DeleteEntity(fencePed)
    end
    fencePed = nil
end

FXRobFenceClient.clearForgerNpc = function()
    if forgerPed and DoesEntityExist(forgerPed) then
        exports.ox_target:removeLocalEntity(forgerPed)
        DeleteEntity(forgerPed)
    end
    forgerPed = nil
end

FXRobFenceClient.openForgerMenu = function()
    if forgerOpen then return end
    local data = lib.callback.await('fxrob:server:getForgerMenu', false)
    if not data then
        exports.qbx_core:Notify('Kalpazan şu anda çalışmıyor.', 'error')
        return
    end
    forgerOpen = true
    SetNuiFocus(true, true)
    SendNUIMessage({ action = 'forgerOpen', data = data })
end

FXRobFenceClient.closeForgerMenu = function()
    if not forgerOpen then return end
    forgerOpen = false
    SetNuiFocus(false, false)
    SendNUIMessage({ action = 'forgerClose' })
end

FXRobFenceClient.spawnForgerNpc = function(cfg)
    forgerSpawnSeq = forgerSpawnSeq + 1
    local seq = forgerSpawnSeq

    if not cfg or cfg.enabled == false then
        cfg = lib.callback.await('fxrob:server:getForgerConfig', false)
        if seq ~= forgerSpawnSeq then return end
    end
    FXRobFenceClient.clearForgerNpc()
    if not cfg or cfg.enabled == false or not cfg.npc or not cfg.npc.x then return end

    local hash = joaat(cfg.npc.model or 'g_m_m_chemwork_01')
    lib.requestModel(hash)
    if seq ~= forgerSpawnSeq then
        SetModelAsNoLongerNeeded(hash)
        return
    end
    -- yield sonrası araya giren çağrıdan kalan NPC'yi son kez temizle
    FXRobFenceClient.clearForgerNpc()

    local p = CreatePed(0, hash, cfg.npc.x + 0.0, cfg.npc.y + 0.0, cfg.npc.z + 0.0, (cfg.npc.w or 0.0) + 0.0, false, false)
    SetModelAsNoLongerNeeded(hash)
    FreezeEntityPosition(p, true)
    SetEntityInvincible(p, true)
    SetBlockingOfNonTemporaryEvents(p, true)
    TaskStartScenarioInPlace(p, 'WORLD_HUMAN_CLIPBOARD', 0, true)
    exports.ox_target:addLocalEntity(p, {
        {
            name = 'fxrob_forger_open',
            icon = 'fa-solid fa-bomb',
            label = 'Kalpazan ile Görüş (Bomba Üretimi)',
            distance = 2.6,
            onSelect = function()
                FXRobFenceClient.openForgerMenu()
            end,
        },
    })
    forgerPed = p
end

FXRobFenceClient.openMenu = function()
    if fenceOpen then return end
    local data = lib.callback.await('fxrob:server:getFenceMenu', false)
    if not data then
        exports.qbx_core:Notify('Alıcı şu anda kapalı.', 'error')
        return
    end
    fenceOpen = true
    SetNuiFocus(true, true)
    SendNUIMessage({ action = 'fenceOpen', data = data })
end

FXRobFenceClient.closeMenu = function()
    if not fenceOpen then return end
    fenceOpen = false
    SetNuiFocus(false, false)
    SendNUIMessage({ action = 'fenceClose' })
end

FXRobFenceClient.spawnNpc = function(cfg)
    FXRobFenceClient.clearNpc()
    if not cfg or cfg.enabled == false or not cfg.npc or not cfg.npc.x then return end
    local hash = joaat(cfg.npc.model or 'a_m_m_salton_03')
    lib.requestModel(hash)
    local p = CreatePed(0, hash, cfg.npc.x + 0.0, cfg.npc.y + 0.0, cfg.npc.z + 0.0, (cfg.npc.w or 0.0) + 0.0, false, false)
    SetModelAsNoLongerNeeded(hash)
    FreezeEntityPosition(p, true)
    SetEntityInvincible(p, true)
    SetBlockingOfNonTemporaryEvents(p, true)
    TaskStartScenarioInPlace(p, 'WORLD_HUMAN_SMOKING', 0, true)
    exports.ox_target:addLocalEntity(p, {
        {
            name = 'fxrob_fence_open',
            icon = 'fa-solid fa-sack-dollar',
            label = 'Eşya / Hurda Sat (Eskici)',
            distance = 2.6,
            onSelect = function()
                FXRobFenceClient.openMenu()
            end,
        },
    })
    fencePed = p
end

RegisterNUICallback('fenceClose', function(_, cb)
    FXRobFenceClient.closeMenu()
    cb('ok')
end)

RegisterNUICallback('fenceSell', function(data, cb)
    local res = lib.callback.await('fxrob:server:sellFenceItem', false, data and data.item, data and data.mode)
    if res and res.message then
        exports.qbx_core:Notify(res.message, res.ok and 'success' or 'error')
    end
    cb({ ok = res and res.ok, data = res and res.data })
end)

RegisterNUICallback('fenceSellAll', function(_, cb)
    local res = lib.callback.await('fxrob:server:sellFenceAll', false)
    if res and res.message then
        exports.qbx_core:Notify(res.message, res.ok and 'success' or 'error')
    end
    cb({ ok = res and res.ok, data = res and res.data })
end)

RegisterNUICallback('forgerClose', function(_, cb)
    FXRobFenceClient.closeForgerMenu()
    cb('ok')
end)

RegisterNUICallback('forgerSubmit', function(_, cb)
    local res = lib.callback.await('fxrob:server:forgerSubmit', false)
    if res and res.message then
        exports.qbx_core:Notify(res.message, res.ok and 'success' or 'error')
    end
    cb({ ok = res and res.ok, data = res and res.data })
end)

RegisterNUICallback('forgerClaim', function(_, cb)
    local res = lib.callback.await('fxrob:server:forgerClaim', false)
    if res and res.message then
        exports.qbx_core:Notify(res.message, res.ok and 'success' or 'error')
    end
    if res and not res.data then
        FXRobFenceClient.closeForgerMenu()
        FXRobFenceClient.spawnForgerNpc()
    end
    cb({ ok = res and res.ok, data = res and res.data })
end)

RegisterNetEvent('fxrob:client:syncFenceNpc', function(cfg)
    FXRobFenceClient.spawnNpc(cfg)
end)

RegisterNetEvent('fxrob:client:syncForgerNpc', function(cfg)
    FXRobFenceClient.spawnForgerNpc(cfg)
end)

CreateThread(function()
    Wait(1400)
    local cfg = lib.callback.await('fxrob:server:getFenceConfig', false)
    FXRobFenceClient.spawnNpc(cfg)
    FXRobFenceClient.spawnForgerNpc()
end)

AddEventHandler('onResourceStop', function(res)
    if res ~= GetCurrentResourceName() then return end
    FXRobFenceClient.closeMenu()
    FXRobFenceClient.closeForgerMenu()
    FXRobFenceClient.clearNpc()
    FXRobFenceClient.clearForgerNpc()
end)
