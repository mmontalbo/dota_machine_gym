-- Custom Events Library for Panorama communication

if CustomEvents == nil then
    CustomEvents = {}
end

function CustomEvents:SendToPlayer(playerID, eventName, data)
    local player = PlayerResource:GetPlayer(playerID)
    if player then
        CustomGameEventManager:Send_ServerToPlayer(player, eventName, data)
    end
end

function CustomEvents:SendToAllClients(eventName, data)
    CustomGameEventManager:Send_ServerToAllClients(eventName, data)
end

function CustomEvents:SendToTeam(team, eventName, data)
    local playerCount = PlayerResource:GetPlayerCount()
    for i = 0, playerCount - 1 do
        if PlayerResource:GetTeam(i) == team then
            self:SendToPlayer(i, eventName, data)
        end
    end
end